use crate::AgentShellCommand;
use crate::CloudTerrastodonShellContext;
use crate::HelpCommand;
use crate::ShellContextKind;
use crate::shell_help_command::ShellHelpCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_ctmp::Command;
use cloud_terrastodon_mods::Snapshot;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeSet;

impl AgentShellCommand {
    /// Inventory for notebook and agent discovery. Keep context filtering
    /// independent of permission to invoke or disclose any result.
    pub fn discover(
        context: &CloudTerrastodonShellContext,
        read_only: bool,
    ) -> Result<Vec<(String, String)>> {
        let snapshot = crate::mod_catalogue::live_catalogue()?;
        let mut commands = Self::catalogue_for_context(context)?
            .into_iter()
            .filter(|cmd| {
                snapshot
                    .as_ref()
                    .is_none_or(|s| s.has_builtin(cmd.mod_id()))
            })
            .filter(|cmd| !read_only || cmd.supports_read_only_invocation())
            .map(|cmd| (cmd.display_name(), cmd.description.clone()))
            .collect::<Vec<_>>();
        if let Some(snapshot) = snapshot
            && !context.has(ShellContextKind::RuleEvaluation)
        {
            for (_, descriptor) in snapshot.foreign() {
                for root in &descriptor.commands {
                    let Some(tree) = ShellHelpCommand::imported(root, "", Some(context), true)
                    else {
                        continue;
                    };
                    for leaf in tree.leaves() {
                        if read_only
                            && (leaf.effects.is_empty()
                                || leaf
                                    .effects
                                    .iter()
                                    .any(|e| *e != cloud_terrastodon_registry::Effect::Read))
                        {
                            continue;
                        }
                        commands.push((
                            leaf.path.clone(),
                            leaf.description.clone().unwrap_or_default(),
                        ));
                    }
                }
            }
        }
        commands.sort();
        Ok(commands)
    }
}

impl ShellHelpCommand {
    fn imported(
        command: &Command,
        parent: &str,
        context: Option<&CloudTerrastodonShellContext>,
        parent_agent: bool,
    ) -> Option<Self> {
        if context.is_some_and(|ctx| command.required_contexts.iter().any(|kind| !ctx.has(*kind))) {
            return None;
        }
        let path = format!("{parent} {}", command.name).trim_start().to_owned();
        let leaf = command.children.is_empty();
        let agent = parent_agent
            && command.required_contexts.iter().all(|kind| {
                matches!(
                    kind,
                    ShellContextKind::AgentChatThread | ShellContextKind::RuleRefinement
                )
            });
        let subcommands = command
            .children
            .iter()
            .filter_map(|child| Self::imported(child, &path, context, agent))
            .collect::<Vec<_>>();
        if !leaf && subcommands.is_empty() {
            return None;
        }
        Some(Self {
            name: command.name.clone(),
            path,
            aliases: command.aliases.clone(),
            description: command.description.clone(),
            details: command.details.clone(),
            arguments: command.arguments.clone(),
            subcommands,
            effects: command
                .contract
                .as_ref()
                .map(|op| op.effects.clone())
                .unwrap_or_default(),
            ask_by_default: leaf.then_some(true),
            available_to_agent: leaf.then_some(agent),
        })
    }

    pub fn active_tree(
        snapshot: &Snapshot,
        context: Option<&CloudTerrastodonShellContext>,
    ) -> Result<Self> {
        let root = Self::find(&[])?;
        let builtin = match context {
            Some(ctx) => AgentShellCommand::catalogue_for_context(ctx)?,
            None => AgentShellCommand::catalogue()
                .map_err(|error| eyre!("{error:#}"))?
                .iter()
                .collect(),
        };
        let allowed = builtin
            .into_iter()
            .filter(|cmd| snapshot.has_builtin(cmd.mod_id()))
            .flat_map(|cmd| {
                std::iter::once(cmd.name.as_str()).chain(cmd.aliases.iter().map(String::as_str))
            })
            .collect::<BTreeSet<_>>();
        let mut tree = root.filter_allowed(&allowed).unwrap_or_else(|| {
            let mut empty = root.clone();
            empty.subcommands.clear();
            empty
        });
        if !context.is_some_and(|ctx| ctx.has(ShellContextKind::RuleEvaluation)) {
            for (_, descriptor) in snapshot.foreign() {
                tree.subcommands.extend(
                    descriptor
                        .commands
                        .iter()
                        .filter_map(|cmd| Self::imported(cmd, "", context, true)),
                );
            }
        }
        tree.subcommands.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(tree)
    }

    pub fn leaves(&self) -> Vec<&Self> {
        let mut leaves = Vec::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            if node.subcommands.is_empty() && !node.path.is_empty() {
                leaves.push(node);
            }
            pending.extend(node.subcommands.iter().rev());
        }
        leaves
    }

    pub(crate) fn render_live(&self, short: bool) -> String {
        self.leaves()
            .into_iter()
            .map(|node| {
                if short {
                    return node.path.clone();
                }
                let mut line = node.path.clone();
                for arg in &node.arguments {
                    let label = if arg.flags.is_empty() {
                        format!("<{}>", arg.name)
                    } else {
                        arg.flags.join("/")
                    };
                    line.push(' ');
                    if arg.required {
                        line.push_str(&label);
                    } else {
                        line.push_str(&format!("[{label}]"));
                    }
                }
                if let Some(summary) = &node.description {
                    line.push_str("  ");
                    line.push_str(summary);
                }
                if !node.aliases.is_empty() {
                    line.push_str(&format!(" ({})", node.aliases.join(", ")));
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl HelpCommand {
    pub(crate) fn live_scope(
        &self,
        snapshot: &Snapshot,
        context: Option<&CloudTerrastodonShellContext>,
    ) -> Result<ShellHelpCommand> {
        snapshot.require_builtin("shell", "help")?;
        let (list, path) = match self.command.as_slice() {
            [head, rest @ ..] if head == "list" => (true, rest),
            path => (false, path),
        };
        ensure!(!self.short || list, "help --short requires help list");
        ensure!(
            !self.short || !self.text,
            "help --short and --text cannot be combined"
        );
        let root = ShellHelpCommand::active_tree(snapshot, context)?;
        let mut node = &root;
        for part in path {
            if let Some(next) = node
                .subcommands
                .iter()
                .find(|child| &child.name == part || child.aliases.contains(part))
            {
                node = next;
            } else {
                if let Some(first) = path.first() {
                    snapshot.diagnose(first)?;
                }
                bail!("unknown shell command {:?}", path.join(" "));
            }
        }
        Ok(node.clone())
    }

    pub(crate) fn live_text(&self, tree: &ShellHelpCommand, snapshot: &Snapshot) -> String {
        if !self.short
            && tree.subcommands.is_empty()
            && let Ok(command) = AgentShellCommand::resolve(&tree.path)
            && snapshot.has_builtin(command.mod_id())
            && let Some(help) = self.native_help(&tree.path)
        {
            return help;
        }
        tree.render_live(self.short)
    }

    pub(crate) fn live_output(
        &self,
        snapshot: &Snapshot,
        context: Option<&CloudTerrastodonShellContext>,
    ) -> Result<CliOutput> {
        let tree = self.live_scope(snapshot, context)?;
        if self.short {
            let paths = tree
                .leaves()
                .iter()
                .map(|node| node.path.clone())
                .collect::<Vec<_>>();
            return Ok(CliOutput::facet_with_text(paths, |paths, writer, _| {
                writer.write_all(paths.join("\n").as_bytes())?;
                Ok(())
            }));
        }
        if self.text {
            return Ok(CliOutput::facet_with_text(
                self.live_text(&tree, snapshot),
                |text, writer, _| {
                    writer.write_all(text.as_bytes())?;
                    Ok(())
                },
            ));
        }
        if self.wants_leaf_text(&tree) {
            let text = self.live_text(&tree, snapshot);
            return Ok(CliOutput::facet_with_text(tree, move |_, writer, _| {
                writer.write_all(text.as_bytes())?;
                Ok(())
            })
            .with_default_format(cloud_terrastodon_app::OutputFormat::Text));
        }
        Ok(CliOutput::facet_with_text(tree, |tree, writer, _| {
            writer.write_all(tree.render_live(false).as_bytes())?;
            Ok(())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_inherits_provider_contexts() {
        let mut command = Command::new("devices", &[]);
        command
            .required_contexts
            .push(ShellContextKind::InteractiveTerminal);
        command.children.push(Command::new("choose", &[]));
        let terminal = CloudTerrastodonShellContext::terminal();
        let agent = CloudTerrastodonShellContext::agent_chat(true, false);
        let notebook = CloudTerrastodonShellContext::notebook();
        assert!(ShellHelpCommand::imported(&command, "", Some(&agent), true).is_none());
        assert!(ShellHelpCommand::imported(&command, "", Some(&notebook), true).is_none());
        let tree = ShellHelpCommand::imported(&command, "", Some(&terminal), true).unwrap();
        assert_eq!(tree.leaves()[0].available_to_agent, Some(false));
    }
}

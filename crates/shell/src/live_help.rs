use crate::AgentShellCommand;
use crate::CloudTerrastodonShellContext;
use crate::HelpCommand;
use crate::ShellContextKind;
use crate::shell_help_command::ShellHelpCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::output::stdout_supports_ansi_colors;
use cloud_terrastodon_app::output::styled_preview_active;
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
    /// Render a foreign CTMP provider command using Figue's section layout and
    /// ANSI palette when no in-process Rust `Shape` exists.
    pub(crate) fn render_foreign_leaf_help(&self, styled: bool) -> String {
        let heading = |title: &str| {
            if styled {
                format!("\x1b[33;1m{title}\x1b[0m:")
            } else {
                format!("{title}:")
            }
        };
        let token = |text: &str| {
            if styled {
                format!("\x1b[32m{text}\x1b[0m")
            } else {
                text.to_owned()
            }
        };

        let mut out = String::new();
        out.push_str(&self.path);
        out.push('\n');
        if let Some(description) = self.description.as_deref().filter(|d| !d.trim().is_empty()) {
            out.push('\n');
            out.push_str(description.trim());
            out.push('\n');
        }
        if let Some(details) = self.details.as_deref().filter(|d| !d.trim().is_empty()) {
            out.push('\n');
            out.push_str(details.trim());
            out.push('\n');
        }

        let positionals: Vec<_> = self
            .arguments
            .iter()
            .filter(|arg| arg.flags.is_empty())
            .collect();
        let options: Vec<_> = self
            .arguments
            .iter()
            .filter(|arg| !arg.flags.is_empty())
            .collect();

        out.push('\n');
        out.push_str(&heading("USAGE"));
        out.push_str("\n    ");
        out.push_str(&self.path);
        if !options.is_empty() {
            out.push_str(" [OPTIONS]");
        }
        for arg in &positionals {
            let name = arg.name.to_uppercase();
            if arg.required {
                out.push_str(&format!(" <{name}>"));
            } else {
                out.push_str(&format!(" [{name}]"));
            }
        }
        out.push('\n');

        if !positionals.is_empty() {
            out.push('\n');
            out.push_str(&heading("ARGUMENTS"));
            out.push('\n');
            for arg in &positionals {
                out.push_str("        ");
                out.push_str(&token(&format!("<{}>", arg.name.to_uppercase())));
                if arg.required {
                    out.push_str(" [Required]");
                }
                if let Some(summary) = arg.description.as_deref().filter(|d| !d.trim().is_empty()) {
                    out.push_str("\n            ");
                    out.push_str(summary.trim());
                }
                if !arg.accepted_values.is_empty() {
                    out.push_str("\n            [possible values: ");
                    out.push_str(&arg.accepted_values.join(", "));
                    out.push(']');
                }
                out.push('\n');
            }
        }

        if !options.is_empty() {
            out.push('\n');
            out.push_str(&heading("OPTIONS"));
            out.push('\n');
            for arg in &options {
                out.push_str("        ");
                let styled_flags: Vec<_> = arg.flags.iter().map(|flag| token(flag)).collect();
                out.push_str(&styled_flags.join(", "));
                if !arg.counted && arg.value_type != "bool" {
                    let placeholder = arg
                        .label
                        .as_deref()
                        .map(str::to_uppercase)
                        .unwrap_or_else(|| arg.value_type.to_uppercase());
                    out.push_str(&format!(" <{placeholder}>"));
                }
                if arg.required {
                    out.push_str(" [Required]");
                }
                if let Some(summary) = arg.description.as_deref().filter(|d| !d.trim().is_empty()) {
                    out.push_str("\n            ");
                    out.push_str(summary.trim());
                }
                out.push('\n');
            }
        }

        out.trim_end().to_owned()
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

    pub(crate) fn live_text_with_style(
        &self,
        tree: &ShellHelpCommand,
        snapshot: &Snapshot,
        styled: bool,
    ) -> String {
        if self.short {
            return tree.render_live(true);
        }
        let render_leaf = |leaf: &ShellHelpCommand| {
            if let Ok(command) = AgentShellCommand::resolve(&leaf.path)
                && snapshot.has_builtin(command.mod_id())
            {
                return self.render_command_help(command, styled);
            }
            leaf.render_foreign_leaf_help(styled)
        };
        if tree.subcommands.is_empty() && !tree.path.is_empty() {
            return render_leaf(tree);
        }
        if !tree.path.is_empty() && self.command.first().map(String::as_str) != Some("list") {
            let leaves = tree.leaves();
            let all_builtin = !leaves.is_empty()
                && leaves.iter().all(|leaf| {
                    AgentShellCommand::resolve(&leaf.path)
                        .is_ok_and(|command| snapshot.has_builtin(command.mod_id()))
                });
            if all_builtin && let Some(help) = self.render_native_help_styled(&tree.path, styled) {
                return help;
            }
            if !leaves.is_empty() {
                return leaves
                    .into_iter()
                    .map(render_leaf)
                    .collect::<Vec<_>>()
                    .join("\n\n");
            }
        }
        tree.render_live(false)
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
                self.live_text_with_style(&tree, snapshot, false),
                |text, writer, _| {
                    writer.write_all(text.as_bytes())?;
                    Ok(())
                },
            ));
        }
        let prefer_text = self.wants_command_text(&tree);
        let help = self.clone();
        let snapshot = snapshot.clone();
        let output = CliOutput::facet_with_text(tree, move |tree, writer, _| {
            let styled = styled_preview_active() || stdout_supports_ansi_colors();
            let text = help.live_text_with_style(tree, &snapshot, styled);
            writer.write_all(text.as_bytes())?;
            Ok(())
        });
        Ok(if prefer_text {
            output.with_default_format(cloud_terrastodon_app::OutputFormat::Text)
        } else {
            output
        })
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

    #[test]
    fn live_catalogue_renders_genuine_figue_styled_help_for_shell_builtins() -> Result<()> {
        use cloud_terrastodon_app::OutputFormat;
        use cloud_terrastodon_ctmp::Manifest;
        use cloud_terrastodon_ctmp::ModDescriptor;
        use cloud_terrastodon_ctmp::PROTOCOL;
        use cloud_terrastodon_mods::Build;
        use cloud_terrastodon_mods::Origin;
        use cloud_terrastodon_mods::Store;
        use std::collections::BTreeMap;
        use teamy_cancellation::CancellationToken;

        let dir = tempfile::tempdir()?;
        let store = Store::new(
            dir.path().to_path_buf(),
            Build {
                digest: "test-digest".into(),
                origin: Origin::BuiltIn,
                manifest: Manifest {
                    protocol: PROTOCOL,
                    provider: "cloud-terrastodon".into(),
                    version: "0.0.0-test".into(),
                    mods: vec![ModDescriptor {
                        id: "shell".into(),
                        commands: vec![
                            Command::new("help", &[]),
                            Command::new("variable", &[]),
                            Command::new("as", &[]),
                        ],
                        things: BTreeMap::new(),
                    }],
                    dependencies: BTreeMap::new(),
                },
            },
        )?;
        let initial = store.snapshot()?;
        let edits: Vec<_> = initial
            .rows
            .iter()
            .flat_map(|row| {
                [
                    cloud_terrastodon_mods::Change::Permit(row.key.clone()),
                    cloud_terrastodon_mods::Change::Activate(row.key.clone()),
                ]
            })
            .collect();
        let snapshot = store.change(&edits)?;
        CancellationToken::new().with_scope(|scope| {
            for (path, expected_marker) in [
                (vec!["variable", "set"], "<NAME>"),
                (vec!["as"], "--max-tokens"),
            ] {
                let help = HelpCommand {
                    command: path.into_iter().map(str::to_owned).collect(),
                    short: false,
                    text: false,
                };
                let output = help.live_output(&snapshot, None)?;
                let styled = output
                    .render_styled_preview(OutputFormat::Text, &scope)?
                    .unwrap();
                assert!(
                    styled.contains("\x1b["),
                    "expected Figue ANSI styling in live preview:\n{styled}"
                );
                assert!(
                    styled.contains("\x1b[32m"),
                    "expected Figue green flag/argument styling:\n{styled}"
                );
                let plain = output
                    .render(Some(OutputFormat::Text), false, &scope)?
                    .unwrap();
                assert!(!plain.contains('\x1b'), "plain text leaked ANSI:\n{plain}");
                assert!(plain.contains("USAGE:"), "missing Figue USAGE:\n{plain}");
                assert!(
                    plain.contains(expected_marker),
                    "missing {expected_marker} in Figue help:\n{plain}"
                );
                assert_eq!(strip_ansi_escapes::strip_str(&styled), plain);
            }

            let group = HelpCommand {
                command: vec!["variable".into()],
                short: false,
                text: false,
            }
            .live_output(&snapshot, None)?;
            let group_styled = group
                .render_styled_preview(OutputFormat::Text, &scope)?
                .unwrap();
            assert!(group_styled.contains("\x1b[32m"));
            assert!(group_styled.contains("variable set"));
            assert!(group_styled.contains("variable show"));
            assert!(group_styled.contains("variable unset"));
            Ok(())
        })
    }
}

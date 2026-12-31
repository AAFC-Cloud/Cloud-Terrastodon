use crate::AgentShellCommand;
use crate::CloudTerrastodonShellContext;
use crate::ShellStageGlobalArgs;
use crate::mod_catalogue::live_catalogue;
use crate::shell_cli_source::ShellCliSource;
use crate::shell_help_command::ShellHelpCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::output::stdout_supports_ansi_colors;
use cloud_terrastodon_app::output::styled_preview_active;
use cloud_terrastodon_app::output::with_styled_ansi_colors;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeSet;
use teamy_cancellation::CancellationScope;

/// Show the commands available in the shell.
#[derive(Clone, Facet)]
pub struct HelpCommand {
    /// Command path, or `list` followed by an optional command path to list available commands.
    #[facet(figue::positional, default)]
    pub command: Vec<String>,
    /// Show only command paths with `help list`.
    #[facet(figue::named, default)]
    pub short: bool,
    /// Return plain help text as the pipeline value for text operations.
    #[facet(figue::named, default)]
    pub text: bool,
}

impl HelpCommand {
    /// Translate alternate help spellings after Figue has rejected a shell invocation.
    pub(crate) fn normalize_request(args: &[String]) -> Result<Option<Vec<String>>> {
        if args.iter().any(|arg| arg == "--") {
            return Ok(None);
        }
        let suffix_help = args
            .last()
            .is_some_and(|arg| arg == "--help" || arg == "-h");
        if !suffix_help && !args.iter().any(|arg| arg == "help") {
            return Ok(None);
        }

        let walk = |schema: &'static figue::Schema| {
            let mut level = schema.args();
            let mut path = Vec::new();
            for arg in args {
                let Some(subcommand) = level.find_subcommand(arg) else {
                    break;
                };
                path.push(subcommand.cli_name().to_owned());
                level = subcommand.args();
            }
            (path, level)
        };
        let (mut path, mut level) = walk(ShellCliSource::embedded_schema()?);
        if path.is_empty() {
            (path, level) = walk(ShellCliSource::get()?.schema()?);
        }
        let rest = &args[path.len()..];
        let mut help = vec!["help".to_owned()];
        if suffix_help && (rest.len() == 1 || !path.is_empty() && !level.has_subcommands()) {
            help.extend(path);
        } else if !path.is_empty() && level.has_subcommands() {
            match rest {
                [marker] if marker == "help" => help.extend(path),
                [marker, list, options @ ..] if marker == "help" && list == "list" => {
                    help.push(list.clone());
                    help.extend(path);
                    help.extend_from_slice(options);
                }
                _ => return Ok(None),
            }
        } else {
            return Ok(None);
        }
        Ok(Some(help))
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        if let Some(snapshot) = live_catalogue()? {
            self.live_scope(&snapshot, None)?;
        } else {
            self.command_scope()?;
        }
        let command = AgentShellCommand::for_args(self)?;
        let mut summary = command.name.clone();
        if !self.command.is_empty() {
            summary.push(' ');
            summary.push_str(&self.command.join(" "));
        }
        if self.short {
            summary.push_str(" --short");
        }
        if self.text {
            summary.push_str(" --text");
        }
        Ok((command, summary, false))
    }

    #[cfg(test)]
    pub(crate) fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        self.invoke_in_context(None, scope)
    }

    pub(crate) fn invoke_in_context(
        self,
        context: Option<&CloudTerrastodonShellContext>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        if let Some(snapshot) = live_catalogue()? {
            return self.live_output(&snapshot, context);
        }
        if self.short {
            let paths: Vec<_> = self
                .matching_commands_in_context(context)?
                .into_iter()
                .map(|command| command.name.clone())
                .collect();
            return Ok(CliOutput::facet_with_text(paths, |paths, writer, _| {
                writer.write_all(paths.join("\n").as_bytes())?;
                Ok(())
            }));
        }

        if self.text {
            return Ok(CliOutput::facet_with_text(
                self.text_in_context(context, scope)?,
                |help, writer, _| {
                    writer.write_all(help.as_bytes())?;
                    Ok(())
                },
            ));
        }

        let scope_tree = if let Some(context) = context {
            let allowed: BTreeSet<&str> = self
                .matching_commands_in_context(Some(context))?
                .into_iter()
                .map(|command| command.name.as_str())
                .collect();
            let root = self.command_scope()?;
            root.filter_allowed(&allowed).unwrap_or_else(|| {
                let mut empty = root.clone();
                empty.subcommands.clear();
                empty
            })
        } else {
            self.command_scope()?.clone()
        };
        let owned_context = context.cloned();
        let prefer_text = self.wants_command_text(&scope_tree);
        let output = CliOutput::facet_with_text(scope_tree, move |_, writer, scope| {
            let styled = styled_preview_active() || stdout_supports_ansi_colors();
            writer.write_all(
                self.text_in_context_styled(owned_context.as_ref(), scope, styled)?
                    .as_bytes(),
            )?;
            Ok(())
        });
        Ok(if prefer_text {
            output.with_default_format(cloud_terrastodon_app::OutputFormat::Text)
        } else {
            output
        })
    }

    pub(crate) fn wants_command_text(&self, tree: &ShellHelpCommand) -> bool {
        !self.short
            && !tree.path.is_empty()
            && self.command.first().is_some_and(|name| name != "list")
    }

    /// Render command documentation with genuine Figue ANSI styling for GUI
    /// previews. Piped text output strips styling unless ANSI is requested.
    pub fn preview(&self, scope: &CancellationScope) -> Result<String> {
        self.text_in_context_styled(None, scope, true)
    }

    pub(crate) fn render_native_help_styled(&self, path: &str, styled: bool) -> Option<String> {
        if self.command.is_empty() || self.command[0] == "list" {
            return None;
        }
        let render = ShellCliSource::get().ok()?.native_help?;
        let text = with_styled_ansi_colors(|| render(path))?;
        let help = if styled {
            text
        } else {
            strip_ansi_escapes::strip_str(text)
        };
        Some(help.trim_end().to_owned())
    }

    /// Render a built-in or mounted command through Figue. Native application
    /// CLI leaves use the mounted host CLI so inherited flags and repository
    /// links appear; shell built-ins render directly from their Facet shape.
    pub(crate) fn render_command_help(&self, command: &AgentShellCommand, styled: bool) -> String {
        if let Some(help) = self.render_native_help_styled(&command.name, styled) {
            return help;
        }
        let render = || {
            let description = (command.registration.shape.doc.is_empty()
                && !command.description.is_empty())
            .then(|| command.description.clone());
            figue::generate_help_for_shape(
                command.registration.shape,
                &figue::HelpConfig {
                    program_name: Some(command.name.clone()),
                    description,
                    include_implementation_source_file: true,
                    ..figue::HelpConfig::default()
                },
            )
        };
        let help = if styled {
            with_styled_ansi_colors(render)
        } else {
            strip_ansi_escapes::strip_str(render())
        };
        help.trim_end().to_owned()
    }

    pub(crate) fn static_output_shape(&self) -> Option<ShellPipelineShape> {
        // Leave invalid requests to prepare so schema inspection reports the same error.
        if live_catalogue().ok()?.is_none() {
            self.command_scope().ok()?;
        }
        Some(ShellPipelineShape::reflected(if self.short {
            Vec::<String>::SHAPE
        } else if self.text {
            String::SHAPE
        } else {
            ShellHelpCommand::SHAPE
        }))
    }

    /// Render the same plain text as the shell's help command without executing a command.
    pub fn text(&self, scope: &CancellationScope) -> Result<String> {
        self.text_in_context(None, scope)
    }

    fn text_in_context(
        &self,
        context: Option<&CloudTerrastodonShellContext>,
        scope: &CancellationScope,
    ) -> Result<String> {
        self.text_in_context_styled(context, scope, false)
    }

    fn text_in_context_styled(
        &self,
        context: Option<&CloudTerrastodonShellContext>,
        scope: &CancellationScope,
        styled: bool,
    ) -> Result<String> {
        if let Some(snapshot) = live_catalogue()? {
            return Ok(self.live_text_with_style(
                &self.live_scope(&snapshot, context)?,
                &snapshot,
                styled,
            ));
        }
        let commands = self.matching_commands_in_context(context)?;
        if self.short {
            return Ok(commands
                .into_iter()
                .map(|command| command.name.as_str())
                .collect::<Vec<_>>()
                .join("\n"));
        }
        if self.command.is_empty() {
            let entries = commands
                .into_iter()
                .map(|command| format!("  {}  {}", command.display_name(), command.description))
                .collect::<Vec<_>>()
                .join("\n");
            let stage_options = ShellStageGlobalArgs::help_arguments()?
                .into_iter()
                .map(|argument| {
                    let flag = argument.flags.join(", ");
                    let label = argument
                        .label
                        .as_deref()
                        .map(|label| format!(" <{label}>"))
                        .unwrap_or_default();
                    let description = argument.description.as_deref().unwrap_or_default();
                    format!("  {flag}{label}  {description}")
                })
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(format!(
                "Shell commands\n\n{entries}\n\nStage options (accepted by any shell stage)\n\n{stage_options}\n\nRun help <command> for arguments or help list --short for command paths."
            ));
        }
        if !self.command.is_empty()
            && self.command[0] != "list"
            && let Ok(scope_tree) = self.command_scope()
            && !scope_tree.subcommands.is_empty()
            && let Some(help) = self.render_native_help_styled(&scope_tree.path, styled)
        {
            return Ok(help);
        }
        Ok(commands
            .into_iter()
            .map(|command| {
                scope.bail_if_cancelled()?;
                Ok(self.render_command_help(command, styled))
            })
            .collect::<Result<Vec<_>>>()?
            .join("\n\n"))
    }

    fn matching_commands_in_context(
        &self,
        context: Option<&CloudTerrastodonShellContext>,
    ) -> Result<Vec<&'static AgentShellCommand>> {
        let command_scope = self.command_scope()?;
        let commands: Vec<&'static AgentShellCommand> = match context {
            Some(context) => AgentShellCommand::catalogue_for_context(context)?,
            None => AgentShellCommand::catalogue()
                .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?
                .iter()
                .collect(),
        };
        Ok(commands
            .into_iter()
            .filter(|command| {
                command_scope.contains(&command.name)
                    || command
                        .aliases
                        .iter()
                        .any(|alias| command_scope.contains(alias))
            })
            .collect())
    }

    fn command_scope(&self) -> Result<&'static ShellHelpCommand> {
        let (list, path) = match self.command.as_slice() {
            [command, path @ ..] if command == "list" => (true, path),
            path => (false, path),
        };
        ensure!(!self.short || list, "help --short requires help list");
        ensure!(
            !self.short || !self.text,
            "help --short and --text cannot be combined"
        );
        ShellHelpCommand::find(path)
    }
}

cloud_terrastodon_registry::register_agent_command!(HelpCommand, effects = []);

use crate::AgentShellCommand;
use crate::standalone_shell_as_facet_cli::StandaloneShellAsFacetArgs;
use crate::standalone_shell_as_json_cli::StandaloneShellAsJsonArgs;
use crate::standalone_shell_as_rich_cli::StandaloneShellAsRichArgs;
use crate::standalone_shell_as_text_cli::StandaloneShellAsTextArgs;
use crate::standalone_shell_as_tree_cli::StandaloneShellAsTreeArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::OutputPresentation;
use eyre::Result;
use eyre::bail;
use facet::Facet;

/// Choose how to display the preceding value.
#[derive(Facet)]
pub struct StandaloneShellAsArgs {
    #[facet(figue::subcommand)]
    pub command: StandaloneShellAsCommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum StandaloneShellAsCommand {
    /// Display the preceding value as pretty-printed JSON.
    Json(StandaloneShellAsJsonArgs),
    /// Display the preceding value with Facet's pretty printer.
    Facet(StandaloneShellAsFacetArgs),
    /// Use the value's terminal text renderer.
    Text(StandaloneShellAsTextArgs),
    /// Show a reflected tree.
    Tree(StandaloneShellAsTreeArgs),
    /// Show an interactive table or other structured view when available.
    Rich(StandaloneShellAsRichArgs),
}

impl StandaloneShellAsArgs {
    pub(crate) fn presentation(&self) -> OutputPresentation {
        match self.command {
            StandaloneShellAsCommand::Json(_) => OutputPresentation::Terminal(OutputFormat::Json),
            StandaloneShellAsCommand::Facet(_) => {
                OutputPresentation::Terminal(OutputFormat::FacetPretty)
            }
            StandaloneShellAsCommand::Text(_) => OutputPresentation::Terminal(OutputFormat::Text),
            StandaloneShellAsCommand::Tree(_) => OutputPresentation::Tree,
            StandaloneShellAsCommand::Rich(_) => OutputPresentation::Rich,
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = match &self.command {
            StandaloneShellAsCommand::Json(args) => AgentShellCommand::for_args(args)?,
            StandaloneShellAsCommand::Facet(args) => AgentShellCommand::for_args(args)?,
            StandaloneShellAsCommand::Text(args) => AgentShellCommand::for_args(args)?,
            StandaloneShellAsCommand::Tree(args) => AgentShellCommand::for_args(args)?,
            StandaloneShellAsCommand::Rich(args) => AgentShellCommand::for_args(args)?,
        };
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(self, input: Option<CliOutput>) -> Result<CliOutput> {
        let Some(input) = input else {
            let (command, _, _) = self.prepare()?;
            bail!("{} requires output from a previous command", command.name);
        };
        Ok(input.with_presentation(self.presentation()))
    }
}

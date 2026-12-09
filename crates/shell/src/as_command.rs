use crate::AgentShellCommand;
use crate::as_facet_command::AsFacetCommand;
use crate::as_json_command::AsJsonCommand;
use crate::as_rich_command::AsRichCommand;
use crate::as_text_command::AsTextCommand;
use crate::as_tree_command::AsTreeCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::OutputPresentation;
use eyre::Result;
use eyre::bail;
use facet::Facet;

/// Choose how to display the preceding value.
#[derive(Clone, Facet)]
pub struct AsCommand {
    #[facet(figue::subcommand)]
    pub command: AsSubcommand,
}

#[derive(Clone, Facet)]
#[repr(u8)]
pub enum AsSubcommand {
    /// Display the preceding value as pretty-printed JSON.
    Json(AsJsonCommand),
    /// Display the preceding value with Facet's pretty printer.
    Facet(AsFacetCommand),
    /// Use the value's terminal text renderer.
    Text(AsTextCommand),
    /// Show a reflected tree.
    Tree(AsTreeCommand),
    /// Show an interactive table or other structured view when available.
    Rich(AsRichCommand),
}

impl AsCommand {
    pub(crate) fn presentation(&self) -> OutputPresentation {
        match self.command {
            AsSubcommand::Json(_) => OutputPresentation::Terminal(OutputFormat::Json),
            AsSubcommand::Facet(_) => OutputPresentation::Terminal(OutputFormat::FacetPretty),
            AsSubcommand::Text(_) => OutputPresentation::Terminal(OutputFormat::Text),
            AsSubcommand::Tree(_) => OutputPresentation::Tree,
            AsSubcommand::Rich(_) => OutputPresentation::Rich,
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = match &self.command {
            AsSubcommand::Json(args) => AgentShellCommand::for_args(args)?,
            AsSubcommand::Facet(args) => AgentShellCommand::for_args(args)?,
            AsSubcommand::Text(args) => AgentShellCommand::for_args(args)?,
            AsSubcommand::Tree(args) => AgentShellCommand::for_args(args)?,
            AsSubcommand::Rich(args) => AgentShellCommand::for_args(args)?,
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

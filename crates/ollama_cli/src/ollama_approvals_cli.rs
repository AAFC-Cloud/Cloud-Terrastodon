use crate::OllamaApprovalsListArgs;
use crate::OllamaApprovalsSetArgs;
use crate::OllamaApprovalsSettingsArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Manage saved Agent Chat approvals.
#[derive(Debug, Facet)]
pub struct OllamaApprovalsArgs {
    #[facet(figue::subcommand)]
    pub command: OllamaApprovalsCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum OllamaApprovalsCommand {
    /// Show effective rules for all tool, command, and result gates.
    List(OllamaApprovalsListArgs),
    /// Save one decision rule for future turns.
    Set(OllamaApprovalsSetArgs),
    /// Show or update result limits and the approval override.
    Settings(OllamaApprovalsSettingsArgs),
}

impl OllamaApprovalsArgs {
    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            OllamaApprovalsCommand::List(args) => args.invoke(),
            OllamaApprovalsCommand::Set(args) => args.invoke(executor),
            OllamaApprovalsCommand::Settings(args) => args.invoke(executor),
        }
    }
}

use crate::OllamaApprovalsSettingsArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Manage Agent Chat tool result limits.
#[derive(Debug, Facet)]
pub struct OllamaApprovalsArgs {
    #[facet(figue::subcommand)]
    pub command: OllamaApprovalsCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum OllamaApprovalsCommand {
    /// Show or update tool result limits.
    Settings(OllamaApprovalsSettingsArgs),
}

impl OllamaApprovalsArgs {
    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            OllamaApprovalsCommand::Settings(args) => args.invoke(executor),
        }
    }
}

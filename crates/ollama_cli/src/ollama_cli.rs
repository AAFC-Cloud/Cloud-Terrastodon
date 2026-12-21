use crate::OllamaApprovalsArgs;
use crate::OllamaModelArgs;
use crate::OllamaRunArgs;
use crate::OllamaServerArgs;
use crate::OllamaShellArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Interact with a local Ollama server.
#[derive(Debug, Facet)]
pub struct OllamaArgs {
    #[facet(figue::subcommand)]
    pub command: OllamaCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum OllamaCommand {
    /// Manage Agent Chat tool result limits.
    Approvals(OllamaApprovalsArgs),
    /// Browse locally installed models.
    Model(OllamaModelArgs),
    /// Chat with an installed model.
    Run(OllamaRunArgs),
    /// Manage the default local Ollama server.
    Server(OllamaServerArgs),
    /// Run a typed Agent Chat command pipeline directly.
    Shell(OllamaShellArgs),
}

impl OllamaArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            OllamaCommand::Approvals(args) => args.invoke(executor),
            OllamaCommand::Model(args) => Box::pin(args.invoke(executor)).await,
            OllamaCommand::Run(args) => Box::pin(args.invoke(executor)).await,
            OllamaCommand::Server(args) => Box::pin(args.invoke(executor)).await,
            OllamaCommand::Shell(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}

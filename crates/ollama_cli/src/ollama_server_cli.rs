use crate::OllamaServerStartArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Manage the default local Ollama server.
#[derive(Debug, Facet)]
pub struct OllamaServerArgs {
    #[facet(figue::subcommand)]
    pub command: OllamaServerCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum OllamaServerCommand {
    /// Start an installed local Ollama server and wait until it is ready.
    Start(OllamaServerStartArgs),
}

impl OllamaServerArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            OllamaServerCommand::Start(args) => args.invoke(executor).await,
        }
    }
}

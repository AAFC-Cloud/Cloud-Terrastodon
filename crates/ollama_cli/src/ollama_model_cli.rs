use crate::OllamaModelListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Browse locally installed models.
#[derive(Debug, Facet)]
pub struct OllamaModelArgs {
    #[facet(figue::subcommand)]
    pub command: OllamaModelCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum OllamaModelCommand {
    /// List models installed on the selected Ollama server.
    List(OllamaModelListArgs),
}

impl OllamaModelArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            OllamaModelCommand::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}

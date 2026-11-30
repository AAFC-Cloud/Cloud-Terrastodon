use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use eyre::Result;
use facet::Facet;

/// List models installed on the selected Ollama server.
#[derive(Debug, Facet)]
pub struct OllamaModelListArgs {
    /// Loopback Ollama URL. Defaults to http://127.0.0.1:11434.
    #[facet(figue::named)]
    pub host: Option<OllamaServerUrl>,
    /// Refresh the installed model list.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl OllamaModelListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let models = OllamaModelListRequest {
            server: self.host.map_or_else(OllamaServerUrl::local, Ok)?,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet(models))
    }
}

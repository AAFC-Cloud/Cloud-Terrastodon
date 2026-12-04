use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaModelShowRequest;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use eyre::Result;
use facet::Facet;

/// Show a local model's metadata without loading a runner.
#[derive(Debug, Facet)]
pub struct OllamaModelShowArgs {
    /// An installed model name.
    #[facet(figue::positional)]
    pub model: OllamaModelName,
    /// Loopback Ollama URL. Defaults to http://127.0.0.1:11434.
    #[facet(figue::named)]
    pub host: Option<OllamaServerUrl>,
    /// Inspect a specific runner manifest for a multi-runner model.
    #[facet(figue::named)]
    pub runner: Option<String>,
    /// Refresh the saved model metadata.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl OllamaModelShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let server = self.host.map_or_else(OllamaServerUrl::local, Ok)?;
        let model = OllamaModelListRequest {
            server: server.clone(),
        }
        .resolve_local_model(&self.model, executor)
        .await?;
        executor.cancellation().bail_if_cancelled()?;
        let details = OllamaModelShowRequest {
            server,
            model,
            runner: self.runner,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet(details))
    }
}

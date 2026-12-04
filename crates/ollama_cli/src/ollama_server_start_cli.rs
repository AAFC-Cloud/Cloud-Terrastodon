use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_ollama::OllamaServerStartRequest;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use eyre::Result;
use facet::Facet;

/// Start Ollama at its default loopback address, independently of Cloud Terrastodon.
#[derive(Debug, Facet)]
pub struct OllamaServerStartArgs {}

impl OllamaServerStartArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let server = OllamaServerUrl::local()?;
        let ready = OllamaServerStartRequest.execute(executor).await?;
        Ok(CliOutput::facet_with_text(
            ready,
            move |ready, writer, _| {
                write!(writer, "Ollama {} is ready at {server}", ready.version)?;
                Ok(())
            },
        ))
    }
}

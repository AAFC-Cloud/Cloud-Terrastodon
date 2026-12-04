use arbitrary::Arbitrary;
use cloud_terrastodon_cache::ArtifactRetention;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_ollama_types::OllamaRunningModelListResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Report;
use facet::Facet;
use http::Method;
use std::time::Duration;

/// Inspect the daemon's currently loaded runners via [`GET /api/ps`](https://docs.ollama.com/api/ps).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct OllamaRunningModelListRequest {
    pub server: OllamaServerUrl,
}

impl ExecutableRequest for OllamaRunningModelListRequest {
    type Error = Report;
    type Output = OllamaRunningModelListResponse;

    fn run<'exec>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            // The runner inventory is transient, including when the daemon changes
            // the allocation for a model. Read it fresh without retaining artifacts.
            RestRequest::from_method_and_url_for_service(
                Method::GET,
                self.server.as_url().join("api/ps")?,
                RestService::Ollama,
            )?
            .artifact_retention(ArtifactRetention::Disabled)
            .transport_timeout(Duration::from_secs(2))
            .receive(&executor)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaRunningModelListRequest);
cloud_terrastodon_registry::register_arbitrary!(OllamaRunningModelListRequest);
cloud_terrastodon_registry_execution::register_executable_request!(
    OllamaRunningModelListRequest => OllamaRunningModelListResponse,
    effects = [Read]
);

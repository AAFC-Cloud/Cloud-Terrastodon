use arbitrary::Arbitrary;
use cloud_terrastodon_cache::ArtifactRetention;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_ollama_types::OllamaRunningModelListResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Report;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::time::Duration;

/// Inspect the daemon's currently loaded runners via [`GET /api/ps`](https://docs.ollama.com/api/ps).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct OllamaRunningModelListRequest {
    pub server: OllamaServerUrl,
}

impl Operation for OllamaRunningModelListRequest {
    type Subspace = SingleActionSubspace;
    type Error = Report;
    type Output = OllamaRunningModelListResponse;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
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
            // Allow for Windows loopback TCP refusal latency before the
            // listener reports the connection as closed.
            .transport_timeout(Duration::from_secs(5))
            .receive(&executor)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaRunningModelListRequest);
cloud_terrastodon_registry::register_arbitrary!(OllamaRunningModelListRequest);
cloud_terrastodon_registry::register_operation!(OllamaRunningModelListRequest);

use arbitrary::Arbitrary;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaModelShowBody;
use cloud_terrastodon_ollama_types::OllamaModelShowResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Report;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::sync::Arc;
use std::time::Duration;

/// Inspect an installed model via [POST /api/show](https://docs.ollama.com/api-reference/show-model-details).
///
/// The caller selects an installed local model. This endpoint reads metadata
/// from Ollama's model store without starting an inference runner.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct OllamaModelShowRequest {
    pub server: OllamaServerUrl,
    pub model: OllamaModelName,
    pub runner: Option<String>,
}

impl HasCacheKey for OllamaModelShowRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        let runner = self
            .runner
            .as_deref()
            .map(|runner| format!("runner-{}", sanitize_windows_path_component(runner)))
            .unwrap_or_else(|| "selected".to_owned());
        Ok(CacheKey {
            scope: CacheScope::try_from_components([
                "ollama".to_owned(),
                self.server.as_url().scheme().to_owned(),
                sanitize_windows_path_component(self.server.as_url().authority()),
                "models".to_owned(),
                "show".to_owned(),
                sanitize_windows_path_component(self.model.as_str()),
                runner,
            ])?,
            valid_for: Duration::from_secs(5),
        })
    }
}

impl InvalidatesOwnCacheKey for OllamaModelShowRequest {}

impl Operation for OllamaModelShowRequest {
    type Subspace = SingleActionSubspace;
    type Error = Report;
    type Output = OllamaModelShowResponse;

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
            let cache_key = self.cache_key()?;
            let response = RestRequest::from_method_and_url_for_service(
                Method::POST,
                self.server.as_url().join("api/show")?,
                RestService::Ollama,
            )?
            .cancellation_safe()
            .transport_timeout(Duration::from_secs(5))
            .cache(cache_key)
            .body(facet_json::to_string(&OllamaModelShowBody {
                model: self.model,
                runner: self.runner,
            })?)
            .receive_cached::<OllamaModelShowResponse>(&executor, CacheOperationOwner::of::<Self>())
            .await?;
            Ok(Arc::unwrap_or_clone(response))
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelShowRequest);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelShowRequest);
cloud_terrastodon_registry::register_operation!(OllamaModelShowRequest);

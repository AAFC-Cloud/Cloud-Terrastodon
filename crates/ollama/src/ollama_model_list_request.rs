use arbitrary::Arbitrary;
use cloud_terrastodon_cache::ArtifactRetention;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelListResponse;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Report;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::sync::Arc;
use std::time::Duration;

/// List models known to a local Ollama daemon via [GET /api/tags](https://docs.ollama.com/api/tags).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct OllamaModelListRequest {
    pub server: OllamaServerUrl,
}

impl OllamaModelListRequest {
    /// Resolve an installed model against the daemon's current inventory.
    pub async fn resolve_local_model(
        &self,
        model: &OllamaModelName,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<OllamaModelName> {
        let listed = self
            .rest_request()?
            .artifact_retention(ArtifactRetention::Disabled)
            .receive::<OllamaModelListResponse>(executor)
            .await?;
        let model = model.as_str();
        let latest = if model
            .rsplit('/')
            .next()
            .is_some_and(|name| !name.contains(':'))
        {
            Some(format!("{model}:latest"))
        } else {
            None
        };
        let installed = listed.models.into_iter().find(|entry| {
            entry.name.as_str() == model || latest.as_deref() == Some(entry.name.as_str())
        });
        let Some(installed) = installed else {
            bail!(
                "Ollama model {model} is not installed on {}",
                self.server.as_url()
            );
        };
        ensure!(
            installed.remote_host.is_none() && installed.remote_model.is_none(),
            "Ollama model {model} uses a remote backend"
        );
        Ok(installed.name)
    }

    fn rest_request(&self) -> Result<RestRequest> {
        RestRequest::from_method_and_url_for_service(
            Method::GET,
            self.server.as_url().join("api/tags")?,
            RestService::Ollama,
        )
    }
}

impl HasCacheKey for OllamaModelListRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_components([
                "ollama".to_owned(),
                self.server.as_url().scheme().to_owned(),
                sanitize_windows_path_component(self.server.as_url().authority()),
                "models".to_owned(),
                "list".to_owned(),
            ])?,
            valid_for: Duration::from_secs(5),
        })
    }
}

impl InvalidatesOwnCacheKey for OllamaModelListRequest {}

impl Operation for OllamaModelListRequest {
    type Subspace = SingleActionSubspace;
    type Error = Report;
    type Output = Vec<OllamaModel>;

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
            let response = self
                .rest_request()?
                .cache(self.cache_key()?)
                .receive_cached::<OllamaModelListResponse>(
                    &executor,
                    CacheOperationOwner::of::<Self>(),
                )
                .await?;
            Ok(Arc::unwrap_or_clone(response).models)
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelListRequest);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelListRequest);
cloud_terrastodon_registry::register_operation!(OllamaModelListRequest);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ollama_connection_refused;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use teamy_cancellation::CancellationToken;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn resolve_local_model_preserves_connection_refused_without_retaining_artifacts()
    -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        drop(listener);
        let server: OllamaServerUrl = format!("http://{address}").parse()?;
        let model: OllamaModelName = "demo:latest".parse()?;
        CancellationToken::new()
            .with_async_scope(|scope| async move {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let error = OllamaModelListRequest { server }
                    .resolve_local_model(&model, &executor)
                    .await
                    .expect_err("unbound loopback port should fail with connection refused");
                assert!(ollama_connection_refused(&error), "{error:?}");
                assert!(
                    !format!("{error:#}").contains("sensitive REST execution failed"),
                    "{error:#}"
                );
                assert!(
                    std::fs::read_dir(executor.cache()?.root())?
                        .next()
                        .is_none()
                );
                eyre::Ok(())
            })
            .await
    }
}

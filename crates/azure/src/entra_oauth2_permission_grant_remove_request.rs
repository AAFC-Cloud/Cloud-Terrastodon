use crate::EntraOAuth2PermissionGrantListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::OAuth2PermissionGrantId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CacheInvalidatableRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Arbitrary, Facet)]
pub struct EntraOAuth2PermissionGrantRemoveRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub id: OAuth2PermissionGrantId,
}

impl InvalidatesOwnCacheKey for EntraOAuth2PermissionGrantRemoveRequest {}

impl HasCacheKey for EntraOAuth2PermissionGrantRemoveRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_relative_path(PathBuf::from_iter([
                "ms",
                "graph",
                "DELETE",
                "oauth2PermissionGrants",
                self.authentication.tenant_id.to_string().as_str(),
                self.id.to_string().as_str(),
            ]))?,
            valid_for: Duration::ZERO,
        })
    }
}

impl Operation for EntraOAuth2PermissionGrantRemoveRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = ();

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
        ActionSubspaceSpec::leaf(&[Effect::Write])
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
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            executor
                .deferred(
                    "Finish the submitted Azure mutation and its cache cleanup",
                    |executor| async move {
                        let cache_key = self.cache_key()?;
                        let url = format!(
                            "https://graph.microsoft.com/v1.0/oauth2PermissionGrants/{}",
                            self.id
                        );
                        let execution = RestRequest::new(Method::DELETE, &url)?
                            .authentication(self.authentication.into())
                            .cache(cache_key)
                            .receive_raw_with_decoder(
                                |response| {
                                    response.error_for_status()?;
                                    Ok(())
                                },
                                &executor,
                            )
                            .await;
                        let invalidation = EntraOAuth2PermissionGrantListRequest {
                            authentication: self.authentication,
                        }
                        .invalidate(&executor)
                        .await;
                        match (execution, invalidation) {
                            (Ok(()), Ok(())) => Ok(()),
                            (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
                            (Err(error), Err(cleanup)) => Err(error.wrap_err(format!(
                                "OAuth2 permission grant invalidation also failed: {cleanup:#}"
                            ))),
                        }
                    },
                )
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraOAuth2PermissionGrantRemoveRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraOAuth2PermissionGrantRemoveRequest);
cloud_terrastodon_registry::register_operation!(EntraOAuth2PermissionGrantRemoveRequest);

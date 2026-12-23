use crate::EntraOAuth2PermissionGrantListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::ConsentType;
use cloud_terrastodon_azure_types::EntraServicePrincipalObjectId;
use cloud_terrastodon_azure_types::EntraUserId;
use cloud_terrastodon_azure_types::OAuth2PermissionGrant;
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
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::path::PathBuf;
use std::time::Duration;
use tracing::debug;

#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct EntraOAuth2PermissionGrantCreateRequest {
    pub authentication: AzureBearerAuthenticationSelection,

    pub resource_id: EntraServicePrincipalObjectId,
    pub client_id: EntraServicePrincipalObjectId,
    pub principal_id: EntraUserId,
    pub scope: String,
}

impl InvalidatesOwnCacheKey for EntraOAuth2PermissionGrantCreateRequest {}

impl HasCacheKey for EntraOAuth2PermissionGrantCreateRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_relative_path(PathBuf::from_iter([
                "ms",
                "graph",
                "POST",
                "oauth2PermissionGrants",
                self.authentication.tenant_id.to_string().as_str(),
                self.resource_id.to_string().as_str(),
                self.client_id.to_string().as_str(),
                self.principal_id.to_string().as_str(),
            ]))?,
            valid_for: Duration::ZERO,
        })
    }
}

impl Operation for EntraOAuth2PermissionGrantCreateRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = OAuth2PermissionGrant;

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
                        debug!(
                            "Creating OAuth2 permission grant for {} for {}",
                            self.scope, self.principal_id
                        );
                        let url = "https://graph.microsoft.com/v1.0/oauth2PermissionGrants";
                        let body = OAuth2PermissionGrant {
                            resource_id: self.resource_id,
                            client_id: self.client_id,
                            consent_type: ConsentType::Principal,
                            id: OAuth2PermissionGrantId("".to_string()),
                            principal_id: Some(self.principal_id),
                            scope: self.scope,
                        };
                        let execution =
                            RestRequest::new(Method::POST, url)?
                                .authentication(self.authentication.into())
                                .cache(cache_key)
                                .body(facet_json::to_string_pretty(&body).wrap_err(
                                    "Serializing OAuth2 permission grant creation request",
                                )?)
                                .receive::<OAuth2PermissionGrant>(&executor)
                                .await;
                        let invalidation = EntraOAuth2PermissionGrantListRequest {
                            authentication: self.authentication,
                        }
                        .invalidate(&executor)
                        .await;
                        match (execution, invalidation) {
                            (Ok(created), Ok(())) => Ok(created),
                            (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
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

cloud_terrastodon_registry::register_thing!(EntraOAuth2PermissionGrantCreateRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraOAuth2PermissionGrantCreateRequest);
cloud_terrastodon_registry::register_operation!(EntraOAuth2PermissionGrantCreateRequest);

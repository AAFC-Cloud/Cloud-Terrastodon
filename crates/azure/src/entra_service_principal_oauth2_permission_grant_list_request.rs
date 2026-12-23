use crate::EntraOAuth2PermissionGrantListRequest;
use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraServicePrincipalObjectId;
use cloud_terrastodon_azure_types::OAuth2PermissionGrant;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;

/// List [delegated permissions granted to a service principal](https://learn.microsoft.com/graph/api/serviceprincipal-list-oauth2permissiongrants?view=graph-rest-1.0).
///
/// The list includes both tenant-wide and individual consent. Graph supports
/// the read-only `Directory.Read.All` scope for this endpoint.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct EntraServicePrincipalOAuth2PermissionGrantListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub service_principal_id: EntraServicePrincipalObjectId,
}

impl InvalidatesOwnCacheKey for EntraServicePrincipalOAuth2PermissionGrantListRequest {}

impl HasCacheKey for EntraServicePrincipalOAuth2PermissionGrantListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        // Grant mutations already invalidate the tenant's grant inventory.
        // Keep its service-principal variants under that same scope.
        EntraOAuth2PermissionGrantListRequest {
            authentication: self.authentication,
        }
        .cache_key()?
        .join("service-principal")?
        .join(self.service_principal_id.to_string())
    }
}

impl Operation for EntraServicePrincipalOAuth2PermissionGrantListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<OAuth2PermissionGrant>>;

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
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let url = format!(
                "https://graph.microsoft.com/v1.0/servicePrincipals/{}/oauth2PermissionGrants",
                self.service_principal_id
            );
            MicrosoftGraphHelper::new(url, Some(self.cache_key()?), self.authentication)
                .fetch_all(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalOAuth2PermissionGrantListRequest);
cloud_terrastodon_registry::register_arbitrary!(
    EntraServicePrincipalOAuth2PermissionGrantListRequest
);
cloud_terrastodon_registry::register_operation!(
    EntraServicePrincipalOAuth2PermissionGrantListRequest
);

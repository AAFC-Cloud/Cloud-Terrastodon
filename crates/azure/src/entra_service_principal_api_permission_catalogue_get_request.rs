use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraServicePrincipalApiPermissionCatalogue;
use cloud_terrastodon_azure_types::EntraServicePrincipalLookupId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::path::PathBuf;
use std::sync::Arc;
use url::Url;

/// Read an API's name and permissions from its tenant-local [Graph service principal](https://learn.microsoft.com/graph/api/serviceprincipal-get?view=graph-rest-1.0).
#[must_use = "Bind this request to an executor and await its execution"]
#[derive(Arbitrary, Facet)]
pub struct EntraServicePrincipalApiPermissionCatalogueGetRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub lookup: EntraServicePrincipalLookupId,
}

impl HasCacheKey for EntraServicePrincipalApiPermissionCatalogueGetRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        let (key, id) = match self.lookup {
            EntraServicePrincipalLookupId::ObjectId(id) => ("by-object-id", id.to_string()),
            EntraServicePrincipalLookupId::ApplicationClientId(id) => ("by-app-id", id.to_string()),
        };
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "GET",
            "service-principals",
            self.authentication.tenant_id.to_string().as_str(),
            key,
            &id,
            "api-permission-catalogue",
        ]))
    }
}

impl InvalidatesOwnCacheKey for EntraServicePrincipalApiPermissionCatalogueGetRequest {}

impl Operation for EntraServicePrincipalApiPermissionCatalogueGetRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<EntraServicePrincipalApiPermissionCatalogue>;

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
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let mut url = match self.lookup {
                EntraServicePrincipalLookupId::ObjectId(id) => Url::parse(&format!(
                    "https://graph.microsoft.com/v1.0/servicePrincipals/{id}"
                ))?,
                EntraServicePrincipalLookupId::ApplicationClientId(id) => Url::parse(&format!(
                    "https://graph.microsoft.com/v1.0/servicePrincipals(appId='{id}')"
                ))?,
            };
            url.query_pairs_mut().append_pair(
                "$select",
                "id,appId,appDisplayName,displayName,appRoles,oauth2PermissionScopes",
            );
            RestRequest::from_method_and_url(Method::GET, url)?
                .authentication(self.authentication.into())
                .cache(self.cache_key()?)
                .receive_cached(&executor, CacheOperationOwner::of::<Self>())
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalApiPermissionCatalogueGetRequest);
cloud_terrastodon_registry::register_arbitrary!(
    EntraServicePrincipalApiPermissionCatalogueGetRequest
);
cloud_terrastodon_registry::register_operation!(
    EntraServicePrincipalApiPermissionCatalogueGetRequest
);

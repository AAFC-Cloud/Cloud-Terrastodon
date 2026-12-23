use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraApplicationClientId;
use cloud_terrastodon_azure_types::EntraServicePrincipalIdResponse;
use cloud_terrastodon_azure_types::EntraServicePrincipalObjectId;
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
use cloud_terrastodon_rest::RestHttpError;
use cloud_terrastodon_rest::RestRequest;
use facet::Facet;
use facet::Shape;
use http::Method;
use http::StatusCode;
use std::path::PathBuf;
use url::Url;

/// Resolve the tenant-local service principal ID for an application client ID
/// using the [Microsoft Graph v1.0 alternate-key endpoint](https://learn.microsoft.com/graph/api/serviceprincipal-get?view=graph-rest-1.0).
/// Returns `None` if Graph reports that the principal does not exist.
#[derive(Debug, Clone, Facet, Arbitrary)]
#[facet(traits(Clone))]
#[must_use = "Bind this request to an executor and await its execution"]
pub struct EntraServicePrincipalIdByApplicationIdRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub application_client_id: EntraApplicationClientId,
}

impl HasCacheKey for EntraServicePrincipalIdByApplicationIdRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "GET",
            "service-principals",
            self.authentication.tenant_id.to_string().as_str(),
            "by-app-id",
            self.application_client_id.to_string().as_str(),
        ]))
    }
}

impl InvalidatesOwnCacheKey for EntraServicePrincipalIdByApplicationIdRequest {}

impl Operation for EntraServicePrincipalIdByApplicationIdRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Option<EntraServicePrincipalObjectId>;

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
            let mut url = Url::parse(&format!(
                "https://graph.microsoft.com/v1.0/servicePrincipals(appId='{}')",
                self.application_client_id
            ))?;
            url.query_pairs_mut().append_pair("$select", "id");
            match RestRequest::from_method_and_url(Method::GET, url)?
                .authentication(self.authentication.into())
                .cache(self.cache_key()?)
                .receive_cached::<EntraServicePrincipalIdResponse>(
                    &executor,
                    CacheOperationOwner::of::<Self>(),
                )
                .await
            {
                Ok(principal) => Ok(Some(principal.id)),
                Err(error)
                    if error
                        .downcast_ref::<RestHttpError>()
                        .is_some_and(|error| error.status == StatusCode::NOT_FOUND) =>
                {
                    Ok(None)
                }
                Err(error) => Err(error),
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalIdByApplicationIdRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalIdByApplicationIdRequest);
cloud_terrastodon_registry::register_operation!(EntraServicePrincipalIdByApplicationIdRequest);

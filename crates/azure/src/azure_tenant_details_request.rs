use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::MicrosoftGraphOrganization;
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
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use std::path::PathBuf;
use std::sync::Arc;

#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct AzureTenantDetailsRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for AzureTenantDetailsRequest {}

impl HasCacheKey for AzureTenantDetailsRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "GET",
            "organization",
            self.authentication.tenant_id.to_string().as_ref(),
        ]))
    }
}

impl Operation for AzureTenantDetailsRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<MicrosoftGraphOrganization>;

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
            let url = "https://graph.microsoft.com/v1.0/organization";
            let resp = MicrosoftGraphHelper::new(url, Some(self.cache_key()?), self.authentication)
                .fetch_all::<MicrosoftGraphOrganization>(&executor)
                .await?;
            ensure!(
                resp.len() == 1,
                "Expected exactly one organization in response, got {}",
                resp.len()
            );
            resp.into_iter()
                .next()
                .ok_or_else(|| eyre::eyre!("Organization response is empty"))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantDetailsRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureTenantDetailsRequest);
cloud_terrastodon_registry::register_operation!(AzureTenantDetailsRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureTenantDetailsRequest,
    name = "tenant-details",
    cached
);

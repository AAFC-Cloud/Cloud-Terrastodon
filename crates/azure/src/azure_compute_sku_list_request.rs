use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::ComputeSku;
use cloud_terrastodon_azure_types::ComputeSkuListResponse;
use cloud_terrastodon_azure_types::SubscriptionId;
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
use facet::Facet;
use facet::Shape;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::debug;

#[derive(Arbitrary, Facet)]
pub struct AzureComputeSkuListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub subscription_id: SubscriptionId,
}

impl InvalidatesOwnCacheKey for AzureComputeSkuListRequest {}

impl HasCacheKey for AzureComputeSkuListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "vm",
            "list-skus",
            self.subscription_id.to_string().as_ref(),
        ]))
    }
}

impl Operation for AzureComputeSkuListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<ComputeSku>>;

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
            debug!(
                "Fetching all VM SKUs for subscription {}",
                self.subscription_id
            );
            let url = format!(
                "https://management.azure.com/subscriptions/{}/providers/Microsoft.Compute/skus?api-version=2019-04-01",
                self.subscription_id
            );
            let rtn = RestRequest::new(http::Method::GET, &url)?
                .authentication(self.authentication.into())
                .cache(self.cache_key()?)
                .receive_cached::<ComputeSkuListResponse>(
                    &executor,
                    CacheOperationOwner::of::<AzureComputeSkuListRequest>(),
                )
                .await?
                .value
                .clone();
            debug!(
                "Found {} VM SKUs for subscription {}",
                rtn.len(),
                self.subscription_id
            );
            Ok(rtn)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureComputeSkuListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureComputeSkuListRequest);
cloud_terrastodon_registry::register_operation!(AzureComputeSkuListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureComputeSkuListRequest,
    name = "compute-sku-list",
    cached
);

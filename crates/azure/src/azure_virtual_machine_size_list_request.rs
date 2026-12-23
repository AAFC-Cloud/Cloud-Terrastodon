use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureLocationName;
use cloud_terrastodon_azure_types::SubscriptionId;
use cloud_terrastodon_azure_types::VirtualMachineSize;
use cloud_terrastodon_azure_types::VirtualMachineSizeListResponse;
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

/// List VM sizes in the selected subscription and location.
/// [Compute 2022-11-01](https://learn.microsoft.com/rest/api/compute/virtual-machine-sizes/list?view=rest-compute-2022-11-01).
#[derive(Arbitrary, Facet)]
pub struct AzureVirtualMachineSizeListRequest {
    pub subscription_id: SubscriptionId,
    pub location: AzureLocationName,
    pub authentication: AzureBearerAuthenticationSelection,
}
impl HasCacheKey for AzureVirtualMachineSizeListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "vm",
            "list-sizes",
            &self.subscription_id.to_string(),
            &self.location.to_string(),
        ]))
    }
}
impl InvalidatesOwnCacheKey for AzureVirtualMachineSizeListRequest {}
impl Operation for AzureVirtualMachineSizeListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<VirtualMachineSize>>;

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
            let url = format!(
                "https://management.azure.com/subscriptions/{}/providers/Microsoft.Compute/locations/{}/vmSizes?api-version=2022-11-01",
                self.subscription_id, self.location
            );
            let response = RestRequest::new(http::Method::GET, &url)?
                .authentication(self.authentication.into())
                .cache(self.cache_key()?)
                .receive_cached::<VirtualMachineSizeListResponse>(
                    &executor,
                    CacheOperationOwner::of::<AzureVirtualMachineSizeListRequest>(),
                )
                .await?;
            Ok(response.value.clone())
        })
    }
}
cloud_terrastodon_registry::register_thing!(AzureVirtualMachineSizeListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureVirtualMachineSizeListRequest);
cloud_terrastodon_registry::register_operation!(AzureVirtualMachineSizeListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureVirtualMachineSizeListRequest,
    name = "virtual-machine-size-list",
    cached
);

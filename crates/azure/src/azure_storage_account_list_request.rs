use crate::ResourceGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureStorageAccount;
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
use indoc::indoc;
use std::path::PathBuf;
use std::sync::Arc;

/// Inventory storage accounts with their typed properties and tags through
/// [Azure Resource Graph](https://learn.microsoft.com/en-us/azure/governance/resource-graph/concepts/query-language).
///
/// The same account inventory serves browsing and storage audits. The
/// [`AzureStorageAccount`] model handles the properties reported by both
/// Resource Graph and ARM.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureStorageAccountListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for AzureStorageAccountListRequest {}

impl HasCacheKey for AzureStorageAccountListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "resource_graph",
            "storage_accounts",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}

impl Operation for AzureStorageAccountListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<AzureStorageAccount>>;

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
            ResourceGraphHelper::new(
                indoc! {r#"
                Resources
                | where type == "microsoft.storage/storageaccounts"
                | project id,name,kind,location,sku,properties,tags
            "#},
                Some(self.cache_key()?),
                self.authentication,
            )
            .collect_all::<AzureStorageAccount>(&executor)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureStorageAccountListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureStorageAccountListRequest);
cloud_terrastodon_registry::register_operation!(AzureStorageAccountListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureStorageAccountListRequest,
    name = "storage-account-list",
    cached
);

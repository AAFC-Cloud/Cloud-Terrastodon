use crate::AzureStorageAccountBlobContainerListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureStorageAccountBlobContainerName;
use cloud_terrastodon_azure_types::AzureStorageAccountId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::collections::HashSet;

/// List an account's container names through Azure Resource Manager.
///
/// Projects the names from [`AzureStorageAccountBlobContainerListRequest`],
/// sharing its decoded pages and invalidation scope. This management-plane
/// inventory does not demonstrate permission to access blob data.
/// [Blob Containers - List, 2025-06-01](https://learn.microsoft.com/en-us/rest/api/storagerp/blob-containers/list?view=rest-storagerp-2025-06-01).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureStorageAccountBlobContainerNamesListRequest<'a> {
    pub authentication: AzureBearerAuthenticationSelection,
    pub storage_account_id: Cow<'a, AzureStorageAccountId>,
}

impl<'a> Arbitrary<'a> for AzureStorageAccountBlobContainerNamesListRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            authentication: Arbitrary::arbitrary(u)?,
            storage_account_id: Cow::Owned(AzureStorageAccountId::arbitrary(u)?),
        })
    }
}

impl HasCacheKey for AzureStorageAccountBlobContainerNamesListRequest<'_> {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        AzureStorageAccountBlobContainerListRequest {
            authentication: self.authentication,
            storage_account_id: Cow::Borrowed(&self.storage_account_id),
        }
        .cache_key()
    }
}

impl InvalidatesOwnCacheKey for AzureStorageAccountBlobContainerNamesListRequest<'_> {}

impl Operation for AzureStorageAccountBlobContainerNamesListRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = HashSet<AzureStorageAccountBlobContainerName>;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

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
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<
                AzureStorageAccountBlobContainerListRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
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
            let containers = AzureStorageAccountBlobContainerListRequest {
                authentication: self.authentication,
                storage_account_id: self.storage_account_id,
            }
            .execute(&executor)
            .await?;
            let mut names = HashSet::with_capacity(containers.len());
            for container in containers {
                executor.cancellation().bail_if_cancelled()?;
                names.insert(container.name.clone());
            }
            Ok(names)
        })
    }
}

cloud_terrastodon_registry::register_thing!(
    AzureStorageAccountBlobContainerNamesListRequest<'static>
);
cloud_terrastodon_registry::register_arbitrary!(
    AzureStorageAccountBlobContainerNamesListRequest<'static>
);
cloud_terrastodon_registry::register_operation!(
    AzureStorageAccountBlobContainerNamesListRequest<'static>
);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureStorageAccountBlobContainerNamesListRequest<'static>,
    name = "storage-account-blob-container-names-list",
    cached
);

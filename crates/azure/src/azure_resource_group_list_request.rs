use crate::ResourceGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureResourceGroup;
use cloud_terrastodon_azure_types::ResourceGraphQueryResponse;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionEvent;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthentication;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::has_page_handler;
use cloud_terrastodon_execution::publish_page;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use indoc::indoc;
use std::path::PathBuf;
use std::sync::Arc;
use url::Url;

#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureResourceGroupListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for AzureResourceGroupListRequest {}

impl AzureResourceGroupListRequest {
    /// Publish only the pages of the command's primary request. Nested
    /// resource group lookups for other commands remain private to them.
    pub async fn execute_paged(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> eyre::Result<Vec<Arc<AzureResourceGroup>>> {
        let request = self.execute(executor);
        if !has_page_handler() {
            return request.await;
        }
        let mut delivered = Ok(());
        let output = request
            .observe(|event| {
                if delivered.is_ok()
                    && let ExecutionEvent::CollectionPage { payload, .. } = event
                    && let Some(page) = payload
                        .downcast_ref::<ResourceGraphQueryResponse<Arc<AzureResourceGroup>>>()
                {
                    delivered = publish_page(&page.data);
                }
            })
            .await;
        delivered?;
        output
    }
}

impl HasCacheKey for AzureResourceGroupListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "resource_graph",
            "resource_groups",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}

impl Operation for AzureResourceGroupListRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<AzureResourceGroup>>;
    type Error = eyre::Report;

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

    fn authentication(&self) -> Result<Option<OperationAuthentication>, Self::Error> {
        Ok(Some(OperationAuthentication {
            selection: self.authentication.into(),
            target: Url::parse(
                "https://management.azure.com/providers/Microsoft.ResourceGraph/resources",
            )?,
        }))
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
            ResourceGraphHelper::new(
                indoc! {r#"
                resourcecontainers
                | where type =~ "microsoft.resources/subscriptions/resourcegroups"
                | join kind=leftouter (
                    resourcecontainers
                    | where type =~ "Microsoft.Resources/subscriptions"
                    | project subscriptionId,subscription_name=name
                ) on $left.subscriptionId == $right.subscriptionId
                | project
                    id,
                    tenant_id=tenantId,
                    location,
                    managed_by=managedBy,
                    name,
                    properties,
                    tags,
                    subscription_name
            "#},
                Some(self.cache_key()?),
                self.authentication,
            )
            .collect_all::<AzureResourceGroup>(&executor)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureResourceGroupListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureResourceGroupListRequest);
cloud_terrastodon_registry::register_operation!(AzureResourceGroupListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureResourceGroupListRequest,
    name = "resource-group-list",
    cached
);

use crate::AzureCostQueryRequest;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureCostRow;
use cloud_terrastodon_azure_types::AzureCostScope;
use cloud_terrastodon_azure_types::CostManagementQueryDefinition;
use cloud_terrastodon_cache::CacheInvalidationKeys;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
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

/// Query Azure Cost Management usage data and project the tabular result into typed [`AzureCostRow`] values.
///
/// Official reference:
/// [Query - Usage (2023-11-01)](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureCostRowsRequest<'a> {
    pub authentication: AzureBearerAuthenticationSelection,
    /// Target ARM scope. When `None`, defaults to the authenticated tenant's root management group.
    #[facet(default)]
    pub scope: Option<AzureCostScope>,
    pub query: Cow<'a, CostManagementQueryDefinition>,
}

impl<'a> Arbitrary<'a> for AzureCostRowsRequest<'static> {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            authentication: u.arbitrary()?,
            scope: u.arbitrary()?,
            query: Cow::Owned(u.arbitrary()?),
        })
    }
}

impl CacheInvalidationKeys for AzureCostRowsRequest<'_> {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        Ok(vec![
            AzureCostQueryRequest {
                authentication: self.authentication,
                scope: self.scope.clone(),
                query: Cow::Borrowed(self.query.as_ref()),
            }
            .cache_key()?,
        ])
    }
}

impl Operation for AzureCostRowsRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureCostRow>;
    type Error = eyre::Report;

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
            [action_subspace_ref::<AzureCostQueryRequest<'static>>(
                SingleActionSubspace::Default,
            )],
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
            let result = AzureCostQueryRequest {
                authentication: self.authentication,
                scope: self.scope,
                query: self.query,
            }
            .execute(&executor)
            .await?;
            AzureCostRow::from_query_result(&result)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostRowsRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureCostRowsRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureCostRowsRequest<'static>);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureCostRowsRequest<'static>,
    name = "cost-rows",
    cached
);

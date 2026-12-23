use crate::AzureRoleAssignmentListRequest;
use crate::AzureRoleDefinitionListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::RoleDefinitionsAndAssignments;
use cloud_terrastodon_cache::ArtifactObservation;
use cloud_terrastodon_cache::CacheInvalidationKeys;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::ExecutorKind;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::NonEmptyString;
use cloud_terrastodon_cache::WorkOutput;
use cloud_terrastodon_cache::WorkReuse;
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
use std::path::PathBuf;
use std::sync::Arc;

/// Combine Azure Resource Manager role definitions and assignments for a tenant.
///
/// Both child inventories use
/// [Resource Graph 2022-10-01](https://learn.microsoft.com/rest/api/azureresourcegraph/resourcegraph/resources/resources?view=rest-azureresourcegraph-resourcegraph-2022-10-01).
/// Assembly validates every assignment's definition before sharing the result.
/// The executor tracks both child reads, including hits, so invalidating either
/// inventory expires this combined snapshot. Its aggregate is memory-only.
#[must_use = "Bind this request to an executor and await its execution"]
#[derive(Debug, Clone, Facet, Arbitrary)]
#[facet(traits(Clone))]
pub struct AzureRoleDefinitionsAndAssignmentsListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl HasCacheKey for AzureRoleDefinitionsAndAssignmentsListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "rbac",
            "role-definitions-and-assignments",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}
impl CacheInvalidationKeys for AzureRoleDefinitionsAndAssignmentsListRequest {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        Ok(vec![
            self.cache_key()?,
            AzureRoleDefinitionListRequest {
                authentication: self.authentication,
            }
            .cache_key()?,
            AzureRoleAssignmentListRequest {
                authentication: self.authentication,
            }
            .cache_key()?,
        ])
    }
}
impl Operation for AzureRoleDefinitionsAndAssignmentsListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<RoleDefinitionsAndAssignments>;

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
            [
                action_subspace_ref::<AzureRoleDefinitionListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureRoleAssignmentListRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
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
            let selection = self.authentication.into();
            executor
                .cached_work(
                    ExecutorKind::InProcess,
                    self.cache_key()?,
                    CacheOperationOwner::of::<Self>(),
                    &selection,
                    NonEmptyString::new("list")?,
                    WorkReuse::ReusableRead,
                    move |child| async move {
                        let (definitions, assignments) = child
                            .join2(
                                |child| async move {
                                    AzureRoleDefinitionListRequest {
                                        authentication: self.authentication,
                                    }
                                    .execute(&child)
                                    .await
                                },
                                |child| async move {
                                    AzureRoleAssignmentListRequest {
                                        authentication: self.authentication,
                                    }
                                    .execute(&child)
                                    .await
                                },
                            )
                            .await?;
                        let observation = ArtifactObservation::now();
                        let combined = RoleDefinitionsAndAssignments::try_new(
                            definitions.iter().cloned(),
                            assignments.iter().cloned(),
                        )?;
                        Ok(WorkOutput::new(combined, observation))
                    },
                )?
                .await
        })
    }
}
cloud_terrastodon_registry::register_thing!(AzureRoleDefinitionsAndAssignmentsListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureRoleDefinitionsAndAssignmentsListRequest);
cloud_terrastodon_registry::register_operation!(AzureRoleDefinitionsAndAssignmentsListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureRoleDefinitionsAndAssignmentsListRequest,
    name = "role-definitions-and-assignments-list",
    cached
);

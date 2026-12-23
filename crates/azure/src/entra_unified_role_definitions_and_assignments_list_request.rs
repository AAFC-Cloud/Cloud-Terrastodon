use crate::EntraUnifiedRoleAssignmentListRequest;
use crate::EntraUnifiedRoleDefinitionListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::UnifiedRoleDefinitionsAndAssignments;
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

/// Combine Microsoft Entra unified role definitions and assignments for a tenant.
#[must_use = "Bind this request to an executor and await its execution"]
#[derive(Arbitrary, Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct EntraUnifiedRoleDefinitionsAndAssignmentsListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl CacheInvalidationKeys for EntraUnifiedRoleDefinitionsAndAssignmentsListRequest {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        Ok(vec![
            EntraUnifiedRoleDefinitionListRequest {
                authentication: self.authentication,
            }
            .cache_key()?,
            EntraUnifiedRoleAssignmentListRequest {
                authentication: self.authentication,
            }
            .cache_key()?,
        ])
    }
}
impl Operation for EntraUnifiedRoleDefinitionsAndAssignmentsListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = UnifiedRoleDefinitionsAndAssignments;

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
                action_subspace_ref::<EntraUnifiedRoleDefinitionListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraUnifiedRoleAssignmentListRequest>(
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
            let (definitions, assignments) = executor
                .join2(
                    async |child| {
                        EntraUnifiedRoleDefinitionListRequest {
                            authentication: self.authentication,
                        }
                        .execute(&child)
                        .await
                    },
                    async |child| {
                        EntraUnifiedRoleAssignmentListRequest {
                            authentication: self.authentication,
                        }
                        .execute(&child)
                        .await
                    },
                )
                .await?;
            UnifiedRoleDefinitionsAndAssignments::try_new(definitions, assignments)
        })
    }
}
cloud_terrastodon_registry::register_thing!(EntraUnifiedRoleDefinitionsAndAssignmentsListRequest);
cloud_terrastodon_registry::register_arbitrary!(
    EntraUnifiedRoleDefinitionsAndAssignmentsListRequest
);
cloud_terrastodon_registry::register_operation!(
    EntraUnifiedRoleDefinitionsAndAssignmentsListRequest
);

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraUnifiedRoleDefinitionsAndAssignmentsListRequest,
    name = "unified-role-definitions-and-assignments-list",
    cached
);

use crate::AzureRoleDefinitionsAndAssignmentsListRequest;
use crate::EntraGroupIdListByMemberRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraPrincipalAzureRoleAssignment;
use cloud_terrastodon_azure_types::EntraPrincipalAzureRoleAssignmentReport;
use cloud_terrastodon_azure_types::EntraPrincipalAzureRoleMembershipFailure;
use cloud_terrastodon_azure_types::EntraPrincipalId;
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
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::collections::HashMap;
use std::sync::Arc;

/// Find an Entra principal’s direct and group-based
/// [Azure RBAC assignments](https://learn.microsoft.com/azure/role-based-access-control/role-assignments).
/// The Azure inventory is limited to scopes visible to the authenticated account.
/// Group membership uses [Microsoft Graph v1.0 getMemberGroups](https://learn.microsoft.com/graph/api/directoryobject-getmembergroups?view=graph-rest-1.0).
#[derive(Debug, Clone, Facet, Arbitrary)]
#[facet(traits(Clone))]
#[must_use = "Bind this request to an executor and await its execution"]
pub struct EntraPrincipalAzureRoleAssignmentListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub principal_id: EntraPrincipalId,
}

impl CacheInvalidationKeys for EntraPrincipalAzureRoleAssignmentListRequest {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        let mut keys = AzureRoleDefinitionsAndAssignmentsListRequest {
            authentication: self.authentication,
        }
        .cache_keys_to_invalidate()?;
        keys.push(
            EntraGroupIdListByMemberRequest {
                authentication: self.authentication,
                principal_id: self.principal_id,
            }
            .cache_key()?,
        );
        Ok(keys)
    }
}

impl Operation for EntraPrincipalAzureRoleAssignmentListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = EntraPrincipalAzureRoleAssignmentReport;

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
                action_subspace_ref::<AzureRoleDefinitionsAndAssignmentsListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraGroupIdListByMemberRequest>(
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
            let (inventory, memberships) = executor
                .join2(
                    async |child| {
                        AzureRoleDefinitionsAndAssignmentsListRequest {
                            authentication: self.authentication,
                        }
                        .execute(&child)
                        .await
                    },
                    async |child| {
                        // A membership lookup failure still leaves the direct assignments available.
                        eyre::Ok(
                            EntraGroupIdListByMemberRequest {
                                authentication: self.authentication,
                                principal_id: self.principal_id,
                            }
                            .execute(&child)
                            .await
                            .wrap_err_with(|| {
                                format!(
                                    "Looking up transitive Entra groups for {}",
                                    self.principal_id
                                )
                            }),
                        )
                    },
                )
                .await?;
            executor.cancellation().bail_if_cancelled()?;

            let (groups, membership_failure) = match memberships {
                Ok(response) => (
                    response
                        .value
                        .iter()
                        .copied()
                        .map(|group_id| (EntraPrincipalId::from(group_id), group_id))
                        .collect(),
                    None,
                ),
                Err(report) => (
                    HashMap::new(),
                    Some(EntraPrincipalAzureRoleMembershipFailure { report }),
                ),
            };

            let mut assignments = Vec::new();
            for assignment in inventory.role_assignments.values() {
                executor.cancellation().bail_if_cancelled()?;
                let assigned_group = if assignment.principal_id == self.principal_id {
                    None
                } else {
                    let Some(group_id) = groups.get(&assignment.principal_id) else {
                        continue;
                    };
                    Some(*group_id)
                };
                if let Some(definition) = inventory
                    .role_definitions
                    .get(&assignment.role_definition_id)
                {
                    assignments.push(EntraPrincipalAzureRoleAssignment {
                        assignment: Arc::clone(assignment),
                        role_definition: Arc::clone(definition),
                        assigned_group,
                    });
                }
            }

            Ok(EntraPrincipalAzureRoleAssignmentReport {
                assignments,
                membership_failure,
            })
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraPrincipalAzureRoleAssignmentListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraPrincipalAzureRoleAssignmentListRequest);
cloud_terrastodon_registry::register_operation!(EntraPrincipalAzureRoleAssignmentListRequest);

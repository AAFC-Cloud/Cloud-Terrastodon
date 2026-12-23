use crate::AzureAuditFinding;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::AzureRoleDefinitionsAndAssignmentsListRequest;
use cloud_terrastodon_azure::EntraPrincipalCollection;
use cloud_terrastodon_azure::EntraPrincipalListRequest;
use cloud_terrastodon_azure::RoleDefinitionsAndAssignments;
use cloud_terrastodon_cache::CacheInvalidationKeys;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_command::CancellationScope;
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

/// Identify RBAC assignments whose principal is absent from the selected inventory.
#[derive(Debug, Arbitrary, Facet)]
pub struct AzureUnknownPrincipalAuditRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl CacheInvalidationKeys for AzureUnknownPrincipalAuditRequest {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        let mut keys = EntraPrincipalListRequest {
            authentication: self.authentication,
        }
        .cache_keys_to_invalidate()?;
        keys.extend(
            AzureRoleDefinitionsAndAssignmentsListRequest {
                authentication: self.authentication,
            }
            .cache_keys_to_invalidate()?,
        );
        Ok(keys)
    }
}

impl AzureUnknownPrincipalAuditRequest {
    pub fn evaluate(
        principals: &EntraPrincipalCollection,
        rbac: &RoleDefinitionsAndAssignments,
        cancellation: &CancellationScope,
    ) -> eyre::Result<Vec<AzureAuditFinding>> {
        let mut findings = Vec::new();
        for (assignment, definition) in rbac.iter_role_assignments() {
            cancellation.bail_if_cancelled()?;
            if !principals.contains_key(&assignment.principal_id) {
                findings.push(AzureAuditFinding::UnknownRoleAssignmentPrincipal {
                    principal_id: assignment.principal_id,
                    role_definition_name: definition.display_name.clone(),
                    role_assignment_id: assignment.id.clone(),
                    scope: assignment.scope.clone(),
                });
            }
        }
        Ok(findings)
    }
}

impl Operation for AzureUnknownPrincipalAuditRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureAuditFinding>;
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
            [
                action_subspace_ref::<EntraPrincipalListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureRoleDefinitionsAndAssignmentsListRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let (principals, rbac) = executor
                .join2(
                    async |child| {
                        EntraPrincipalListRequest {
                            authentication: self.authentication,
                        }
                        .execute(&child)
                        .await
                    },
                    async |child| {
                        AzureRoleDefinitionsAndAssignmentsListRequest {
                            authentication: self.authentication,
                        }
                        .execute(&child)
                        .await
                    },
                )
                .await?;
            Self::evaluate(&principals, &rbac, executor.cancellation())
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureUnknownPrincipalAuditRequest);
cloud_terrastodon_registry::register_operation!(AzureUnknownPrincipalAuditRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureUnknownPrincipalAuditRequest);

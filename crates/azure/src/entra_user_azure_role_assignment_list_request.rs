use crate::EntraPrincipalAzureRoleAssignmentListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraPrincipalAzureRoleAssignmentReport;
use cloud_terrastodon_azure_types::EntraUserId;
use cloud_terrastodon_cache::CacheInvalidationKeys;
use cloud_terrastodon_cache::CacheKey;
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

/// Find an Entra user's direct and group-based
/// [Azure RBAC assignments](https://learn.microsoft.com/azure/role-based-access-control/role-assignments).
/// The Azure inventory is limited to scopes visible to the authenticated account.
#[derive(Debug, Clone, Facet, Arbitrary)]
#[facet(traits(Clone))]
#[must_use = "Bind this request to an executor and await its execution"]
pub struct EntraUserAzureRoleAssignmentListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub user_id: EntraUserId,
}

impl From<&EntraUserAzureRoleAssignmentListRequest>
    for EntraPrincipalAzureRoleAssignmentListRequest
{
    fn from(request: &EntraUserAzureRoleAssignmentListRequest) -> Self {
        Self {
            authentication: request.authentication,
            principal_id: request.user_id.into(),
        }
    }
}

impl CacheInvalidationKeys for EntraUserAzureRoleAssignmentListRequest {
    fn cache_keys_to_invalidate(&self) -> eyre::Result<Vec<CacheKey>> {
        EntraPrincipalAzureRoleAssignmentListRequest::from(self).cache_keys_to_invalidate()
    }
}

impl Operation for EntraUserAzureRoleAssignmentListRequest {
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
            [action_subspace_ref::<
                EntraPrincipalAzureRoleAssignmentListRequest,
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
            EntraPrincipalAzureRoleAssignmentListRequest::from(&self)
                .execute(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserAzureRoleAssignmentListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraUserAzureRoleAssignmentListRequest);
cloud_terrastodon_registry::register_operation!(EntraUserAzureRoleAssignmentListRequest);

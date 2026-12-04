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
use facet::Facet;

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

impl ExecutableRequest for EntraUserAzureRoleAssignmentListRequest {
    type Error = eyre::Report;
    type Output = EntraPrincipalAzureRoleAssignmentReport;

    fn bind_authentication(
        &self,
        executor: CloudTerrastodonExecutor,
    ) -> eyre::Result<CloudTerrastodonExecutor> {
        executor.with_authentication_lease(&self.authentication.into())
    }

    fn run<'exec>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
    {
        Box::pin(async move {
            EntraPrincipalAzureRoleAssignmentListRequest::from(&self)
                .execute(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserAzureRoleAssignmentListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraUserAzureRoleAssignmentListRequest);
cloud_terrastodon_registry_execution::register_executable_request!(
    EntraUserAzureRoleAssignmentListRequest => EntraPrincipalAzureRoleAssignmentReport,
    effects = [Read]
);

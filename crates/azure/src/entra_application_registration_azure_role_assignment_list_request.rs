use crate::EntraApplicationRegistrationGetRequest;
use crate::EntraPrincipalAzureRoleAssignmentListRequest;
use crate::EntraServicePrincipalIdByApplicationIdRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraApplicationObjectId;
use cloud_terrastodon_azure_types::EntraApplicationRegistrationAzureRoleAssignmentReport;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use facet::Facet;

/// Find direct and group-based [Azure RBAC assignments](https://learn.microsoft.com/azure/role-based-access-control/role-assignments)
/// for an application registration's tenant-local service principal.
/// The Azure inventory is limited to scopes visible to the authenticated account.
#[derive(Debug, Clone, Facet, Arbitrary)]
#[facet(traits(Clone))]
#[must_use = "Bind this request to an executor and await its execution"]
pub struct EntraApplicationRegistrationAzureRoleAssignmentListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub application_object_id: EntraApplicationObjectId,
    /// Invalidate component requests as their identities become known.
    pub refresh: bool,
}

impl ExecutableRequest for EntraApplicationRegistrationAzureRoleAssignmentListRequest {
    type Error = eyre::Report;
    type Output = EntraApplicationRegistrationAzureRoleAssignmentReport;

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
            let application = EntraApplicationRegistrationGetRequest {
                authentication: self.authentication,
                application_object_id: self.application_object_id,
            }
            .execute(&executor)
            .with_invalidation(self.refresh)
            .await?;
            executor.cancellation().bail_if_cancelled()?;

            let service_principal_id = EntraServicePrincipalIdByApplicationIdRequest {
                authentication: self.authentication,
                application_client_id: application.app_id,
            }
            .execute(&executor)
            .with_invalidation(self.refresh)
            .await?;
            executor.cancellation().bail_if_cancelled()?;

            let roles = match service_principal_id {
                Some(id) => {
                    EntraPrincipalAzureRoleAssignmentListRequest {
                        authentication: self.authentication,
                        principal_id: id.into(),
                    }
                    .execute(&executor)
                    .with_invalidation(self.refresh)
                    .await?
                }
                None => Default::default(),
            };
            Ok(EntraApplicationRegistrationAzureRoleAssignmentReport {
                service_principal_id,
                roles,
            })
        })
    }
}

cloud_terrastodon_registry::register_thing!(
    EntraApplicationRegistrationAzureRoleAssignmentListRequest
);
cloud_terrastodon_registry::register_arbitrary!(
    EntraApplicationRegistrationAzureRoleAssignmentListRequest
);
cloud_terrastodon_registry_execution::register_executable_request!(
    EntraApplicationRegistrationAzureRoleAssignmentListRequest => EntraApplicationRegistrationAzureRoleAssignmentReport,
    effects = [Read]
);

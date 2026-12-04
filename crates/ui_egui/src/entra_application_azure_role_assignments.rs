use crate::entra_principal_azure_role_assignments::EntraPrincipalAzureRoleAssignments;
use cloud_terrastodon_azure::EntraApplicationRegistrationAzureRoleAssignmentReport;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;

/// Azure roles visible for an application registration's tenant-local service principal.
#[derive(Debug)]
pub(crate) struct EntraApplicationAzureRoleAssignments {
    pub service_principal_id: Option<EntraServicePrincipalObjectId>,
    pub roles: EntraPrincipalAzureRoleAssignments,
}

impl From<EntraApplicationRegistrationAzureRoleAssignmentReport>
    for EntraApplicationAzureRoleAssignments
{
    fn from(report: EntraApplicationRegistrationAzureRoleAssignmentReport) -> Self {
        Self {
            service_principal_id: report.service_principal_id,
            roles: report.roles.into(),
        }
    }
}

use crate::EntraPrincipalAzureRoleAssignmentReport;
use crate::EntraServicePrincipalObjectId;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;

/// [Azure RBAC assignments](https://learn.microsoft.com/azure/role-based-access-control/role-assignments)
/// for the tenant-local service principal corresponding to an Entra application registration.
#[derive(Debug, Facet)]
pub struct EntraApplicationRegistrationAzureRoleAssignmentReport {
    /// Absent when the application has no service principal in the selected tenant.
    pub service_principal_id: Option<EntraServicePrincipalObjectId>,
    #[facet(flatten)]
    pub roles: EntraPrincipalAzureRoleAssignmentReport,
}

impl<'a> Arbitrary<'a> for EntraApplicationRegistrationAzureRoleAssignmentReport {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let service_principal_id = Option::<EntraServicePrincipalObjectId>::arbitrary(input)?;
        let roles = match service_principal_id {
            Some(id) => EntraPrincipalAzureRoleAssignmentReport::arbitrary_for(input, id.into())?,
            None => EntraPrincipalAzureRoleAssignmentReport::default(),
        };
        Ok(Self {
            service_principal_id,
            roles,
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraApplicationRegistrationAzureRoleAssignmentReport);
cloud_terrastodon_registry::register_arbitrary!(
    EntraApplicationRegistrationAzureRoleAssignmentReport
);

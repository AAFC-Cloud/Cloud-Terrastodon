use crate::EntraServicePrincipalApplicationRoleId;
use crate::EntraServicePrincipalObjectId;
use arbitrary::Arbitrary;
use facet::Facet;

/// [Graph v1.0 grant body](https://learn.microsoft.com/graph/api/serviceprincipal-post-approleassignedto?view=graph-rest-1.0#request-body)
/// for an application permission. Both principals are tenant-local objects.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
pub struct EntraServicePrincipalAppRoleAssignmentBody {
    pub principal_id: EntraServicePrincipalObjectId,
    pub resource_id: EntraServicePrincipalObjectId,
    pub app_role_id: EntraServicePrincipalApplicationRoleId,
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalAppRoleAssignmentBody);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalAppRoleAssignmentBody);

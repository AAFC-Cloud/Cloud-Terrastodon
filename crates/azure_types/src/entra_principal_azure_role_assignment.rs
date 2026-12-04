use crate::EntraGroupId;
use crate::RoleAssignment;
use crate::RoleDefinition;
use facet::Facet;
use std::sync::Arc;

/// An [Azure RBAC assignment](https://learn.microsoft.com/azure/role-based-access-control/role-assignments)
/// granted directly to an Entra principal or through one of its groups.
#[derive(Debug, Facet)]
pub struct EntraPrincipalAzureRoleAssignment {
    pub assignment: Arc<RoleAssignment>,
    pub role_definition: Arc<RoleDefinition>,
    /// The group receiving the assignment, if the principal gains it through membership.
    pub assigned_group: Option<EntraGroupId>,
}

cloud_terrastodon_registry::register_thing!(EntraPrincipalAzureRoleAssignment);

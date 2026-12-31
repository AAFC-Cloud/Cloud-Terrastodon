use crate::RolePermissionAction;
use crate::UnifiedRoleAssignment;
use crate::UnifiedRoleAssignmentId;
use crate::UnifiedRoleDefinition;
use crate::UnifiedRoleDefinitionCollection;
use crate::UnifiedRoleDefinitionId;
use eyre::bail;
use facet::Facet;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Facet)]
pub struct UnifiedRoleDefinitionsAndAssignments {
    pub role_definitions: UnifiedRoleDefinitionCollection,
    pub role_assignments: HashMap<UnifiedRoleAssignmentId, Arc<UnifiedRoleAssignment>>,
}
impl UnifiedRoleDefinitionsAndAssignments {
    pub fn try_new(
        role_definitions: impl IntoIterator<Item = Arc<UnifiedRoleDefinition>>,
        role_assignments: impl IntoIterator<Item = Arc<UnifiedRoleAssignment>>,
    ) -> eyre::Result<Self> {
        let mut role_definitions = UnifiedRoleDefinitionCollection::new(role_definitions);
        role_definitions.canonicalize();
        let deprecated_role_ids: [UnifiedRoleDefinitionId; 1] = [
            "d65e02d2-0214-4674-8e5d-766fb330e2c0".parse()?, // Email Verified User Creator
        ];
        let role_assignments = role_assignments
            .into_iter()
            .filter(|ra: &Arc<UnifiedRoleAssignment>| {
                // The following roles should not be used. They have been deprecated and will be removed from Microsoft Entra ID in the future.
                // https://learn.microsoft.com/en-us/entra/identity/role-based-access-control/permissions-reference#deprecated-roles
                // We filter them out because entra no longer includes them in the role definitions list, causing validation errors.
                !deprecated_role_ids.contains(&ra.role_definition_id)
            })
            .map(|ra| (ra.id.clone(), ra))
            .collect::<HashMap<_, _>>();
        let rtn = Self {
            role_definitions,
            role_assignments,
        };
        // Validate that all role assignments have a corresponding role definition
        for ra in rtn.role_assignments.values() {
            if !rtn.role_definitions.contains_key(&ra.role_definition_id) {
                bail!(
                    "Role assignment {} references unknown role definition {} ({} definitions loaded)",
                    ra.id,
                    ra.role_definition_id,
                    rtn.role_definitions.len()
                );
            }
        }
        Ok(rtn)
    }
}

impl UnifiedRoleDefinitionsAndAssignments {
    pub fn iter_role_assignments(
        &self,
    ) -> impl Iterator<Item = (&UnifiedRoleAssignment, &UnifiedRoleDefinition)> {
        self.role_assignments.values().filter_map(move |ra| {
            self.role_definitions
                .get(&ra.role_definition_id)
                .map(|rd| (ra.as_ref(), rd.as_ref()))
        })
    }
}

pub trait UnifiedRoleDefinitionsAndAssignmentsIterTools<'a> {
    fn filter_principal(
        self,
        principal_id: &impl AsRef<Uuid>,
    ) -> impl Iterator<Item = (&'a UnifiedRoleAssignment, &'a UnifiedRoleDefinition)>;
    fn filter_satisfying(
        self,
        required_permissions: &[RolePermissionAction],
    ) -> impl Iterator<Item = (&'a UnifiedRoleAssignment, &'a UnifiedRoleDefinition)>;
}
impl<'a, T> UnifiedRoleDefinitionsAndAssignmentsIterTools<'a> for T
where
    T: IntoIterator<Item = (&'a UnifiedRoleAssignment, &'a UnifiedRoleDefinition)>,
{
    fn filter_principal(
        self,
        principal_id: &impl AsRef<Uuid>,
    ) -> impl Iterator<Item = (&'a UnifiedRoleAssignment, &'a UnifiedRoleDefinition)> {
        let principal_id = principal_id.as_ref();
        self.into_iter()
            .filter(move |(ra, _)| ra.principal_id == principal_id)
    }
    fn filter_satisfying(
        self,
        required_permissions: &[RolePermissionAction],
    ) -> impl Iterator<Item = (&'a UnifiedRoleAssignment, &'a UnifiedRoleDefinition)> {
        self.into_iter()
            .filter(move |(_, rd)| rd.satisfies(required_permissions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::UnifiedRoleTemplateId;

    #[test]
    fn assignments_resolve_by_definition_id_with_or_without_a_template() -> eyre::Result<()> {
        let id = UnifiedRoleDefinitionId::new(Uuid::from_u128(1));
        let other_id = UnifiedRoleDefinitionId::new(Uuid::from_u128(2));
        let assignment = Arc::new(UnifiedRoleAssignment {
            id: UnifiedRoleAssignmentId::new("assignment"),
            role_definition_id: id,
            principal_id: Uuid::from_u128(3).into(),
            principal_organization_id: "00000000-0000-0000-0000-000000000004".parse()?,
            directory_scope_id: "/".into(),
            resource_scope: "/".into(),
        });
        for template_id in [Some(UnifiedRoleTemplateId(other_id.to_string())), None] {
            let definition = Arc::new(UnifiedRoleDefinition {
                id,
                template_id,
                description: String::new(),
                display_name: "Custom role".into(),
                is_built_in: false,
                is_enabled: true,
                is_privileged: false,
                resource_scopes: vec!["/".into()],
                role_permissions: Vec::new(),
                version: None,
                inherits_permissions_from: Vec::new(),
                canonicalized: false,
            });
            let roles = UnifiedRoleDefinitionsAndAssignments::try_new(
                [definition.clone()],
                [assignment.clone()],
            )?;
            assert_eq!(
                roles.iter_role_assignments().next(),
                Some((assignment.as_ref(), definition.as_ref()))
            );
            assert!(!roles.role_definitions.contains_key(&other_id));
        }
        Ok(())
    }
}

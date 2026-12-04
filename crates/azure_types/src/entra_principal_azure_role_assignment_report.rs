use crate::EntraGroupId;
use crate::EntraPrincipalAzureRoleAssignment;
use crate::EntraPrincipalAzureRoleMembershipFailure;
use crate::EntraPrincipalId;
use crate::RoleAssignment;
use crate::RoleAssignmentId;
use crate::RoleAssignmentName;
use crate::RoleAssignmentPrincipalType;
use crate::RoleDefinition;
use crate::RoleDefinitionId;
use crate::RoleDefinitionName;
use crate::Scope;
use crate::ScopeImpl;
use crate::SubscriptionId;
use crate::SubscriptionScopedRoleAssignmentId;
use crate::SubscriptionScopedRoleDefinitionId;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use std::sync::Arc;

/// [Azure RBAC assignments](https://learn.microsoft.com/azure/role-based-access-control/role-assignments)
/// for an Entra principal, as visible to the account that queried them.
#[derive(Debug, Default, Facet)]
pub struct EntraPrincipalAzureRoleAssignmentReport {
    pub assignments: Vec<EntraPrincipalAzureRoleAssignment>,
    /// When present, only direct assignments could be evaluated.
    pub membership_failure: Option<EntraPrincipalAzureRoleMembershipFailure>,
}

impl<'a> Arbitrary<'a> for EntraPrincipalAzureRoleAssignmentReport {
    fn arbitrary(input: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let principal_id = EntraPrincipalId::arbitrary(input)?;
        Self::arbitrary_for(input, principal_id)
    }
}

impl EntraPrincipalAzureRoleAssignmentReport {
    pub(crate) fn arbitrary_for(
        input: &mut Unstructured<'_>,
        principal_id: EntraPrincipalId,
    ) -> arbitrary::Result<Self> {
        let membership_failure = bool::arbitrary(input)?.then(|| {
            EntraPrincipalAzureRoleMembershipFailure::from(
                "Synthetic group membership lookup failure".to_owned(),
            )
        });
        let mut assignments = Vec::new();
        if bool::arbitrary(input)? {
            let assigned_group = if membership_failure.is_none() {
                Option::<EntraGroupId>::arbitrary(input)?
                    .filter(|group_id| EntraPrincipalId::from(*group_id) != principal_id)
            } else {
                None
            };
            let assignment_principal = assigned_group.map_or(principal_id, EntraPrincipalId::from);
            let principal_type = match assignment_principal {
                EntraPrincipalId::UserId(_) => Some(RoleAssignmentPrincipalType::User),
                EntraPrincipalId::GroupId(_) => Some(RoleAssignmentPrincipalType::Group),
                EntraPrincipalId::ServicePrincipalId(_) => {
                    Some(RoleAssignmentPrincipalType::ServicePrincipal)
                }
                EntraPrincipalId::Unknown(_) => None,
            };
            let subscription_id = SubscriptionId::arbitrary(input)?;
            let scope = ScopeImpl::Subscription(subscription_id);
            let mut role_definition = RoleDefinition::arbitrary(input)?;
            role_definition.id =
                RoleDefinitionId::SubscriptionScoped(SubscriptionScopedRoleDefinitionId {
                    subscription_id,
                    name: RoleDefinitionName::arbitrary(input)?,
                });
            role_definition.assignable_scopes = vec![scope.expanded_form()];
            let assignment = RoleAssignment {
                id: RoleAssignmentId::SubscriptionScoped(SubscriptionScopedRoleAssignmentId {
                    subscription_id,
                    role_assignment_name: RoleAssignmentName::arbitrary(input)?,
                }),
                scope,
                role_definition_id: role_definition.id.clone(),
                principal_id: assignment_principal,
                principal_type,
                condition: None,
            };
            assignments.push(EntraPrincipalAzureRoleAssignment {
                assignment: Arc::new(assignment),
                role_definition: Arc::new(role_definition),
                assigned_group,
            });
        }
        Ok(Self {
            assignments,
            membership_failure,
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraPrincipalAzureRoleAssignmentReport);
cloud_terrastodon_registry::register_arbitrary!(EntraPrincipalAzureRoleAssignmentReport);

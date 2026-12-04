use crate::EntraResourceAccess;
use crate::EntraResourceAccessKind;
use crate::EntraServicePrincipalApiPermissionCatalogue;
use arbitrary::Arbitrary;
use facet::Facet;

/// A [configured API permission](https://learn.microsoft.com/graph/api/resources/resourceaccess?view=graph-rest-1.0)
/// with metadata from the resource service principal, when available.
#[derive(Debug, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
pub struct EntraConfiguredApiPermission {
    #[facet(flatten)]
    pub declaration: EntraResourceAccess,
    #[arbitrary(default)]
    pub display_name: Option<String>,
    #[arbitrary(default)]
    pub value: Option<String>,
}

impl EntraConfiguredApiPermission {
    pub fn resolve(
        declaration: &EntraResourceAccess,
        catalogue: Option<&EntraServicePrincipalApiPermissionCatalogue>,
    ) -> Self {
        let definition = catalogue.and_then(|catalogue| match declaration.kind {
            EntraResourceAccessKind::Role => catalogue
                .app_roles
                .iter()
                .find(|role| role.id.as_ref() == &declaration.id)
                .map(|role| (Some(role.display_name.as_str()), role.value.as_deref())),
            EntraResourceAccessKind::Scope => catalogue
                .oauth2_permission_scopes
                .iter()
                .find(|scope| scope.id == declaration.id)
                .map(|scope| {
                    let title = [
                        scope.admin_consent_display_name.as_deref(),
                        scope.user_consent_display_name.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .find(|title| !title.trim().is_empty());
                    (title, scope.value.as_deref())
                }),
            EntraResourceAccessKind::Unknown(_) => None,
        });
        let (display_name, value) = definition.unwrap_or_default();
        Self {
            declaration: declaration.clone(),
            display_name: display_name
                .filter(|label| !label.trim().is_empty())
                .map(str::to_owned),
            value: value
                .filter(|label| !label.trim().is_empty())
                .map(str::to_owned),
        }
    }
}

cloud_terrastodon_registry::register_thing!(EntraConfiguredApiPermission);
cloud_terrastodon_registry::register_arbitrary!(EntraConfiguredApiPermission);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_the_declared_kind_and_retains_unresolved_guids() -> eyre::Result<()> {
        let catalogue: EntraServicePrincipalApiPermissionCatalogue = facet_json::from_str(
            r#"{
                "id": "00000000-0000-0000-0000-000000000001",
                "appId": "00000000-0000-0000-0000-000000000002",
                "displayName": "Example API",
                "appRoles": [{
                    "id": "00000000-0000-0000-0000-000000000003",
                    "allowedMemberTypes": ["Application"],
                    "description": "Read without a user",
                    "displayName": "Read all items",
                    "origin": "Application",
                    "isEnabled": true,
                    "value": "Items.Read.All"
                }],
                "oauth2PermissionScopes": [{
                    "id": "00000000-0000-0000-0000-000000000003",
                    "adminConsentDisplayName": null,
                    "userConsentDisplayName": "Read your items",
                    "origin": "Application",
                    "isEnabled": true,
                    "type": "User",
                    "value": "Items.Read"
                }]
            }"#,
        )
        .map_err(|error| eyre::eyre!("{error}"))?;
        let id = "00000000-0000-0000-0000-000000000003".parse()?;
        let role = EntraResourceAccess {
            id,
            kind: EntraResourceAccessKind::Role,
        };
        let scope = EntraResourceAccess {
            id,
            kind: EntraResourceAccessKind::Scope,
        };
        let role = EntraConfiguredApiPermission::resolve(&role, Some(&catalogue));
        let delegated = EntraConfiguredApiPermission::resolve(&scope, Some(&catalogue));
        assert_eq!(role.display_name.as_deref(), Some("Read all items"));
        assert_eq!(delegated.display_name.as_deref(), Some("Read your items"));
        assert_eq!(delegated.value.as_deref(), Some("Items.Read"));

        let unresolved = EntraConfiguredApiPermission::resolve(&scope, None);
        assert_eq!(unresolved.declaration, scope);
        assert_eq!(unresolved.display_name, None);
        Ok(())
    }
}

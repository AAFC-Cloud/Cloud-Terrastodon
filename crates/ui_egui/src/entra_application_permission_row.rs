use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure::EntraApplicationClientId;
use cloud_terrastodon_azure::EntraConfiguredApiPermission;
use cloud_terrastodon_azure::EntraResourceAccessKind;
use facet::Facet;

/// A single configured permission in the app registration's permissions table.
#[derive(Facet)]
pub(crate) struct EntraApplicationPermissionRow {
    pub resource_app_id: EntraApplicationClientId,
    pub api_name: String,
    pub api_link: Option<PortalTabTarget>,
    pub permission_id: String,
    pub permission_name: String,
    pub permission_value: Option<String>,
    pub permission_type: String,
}

impl EntraApplicationPermissionRow {
    pub fn new(
        resource_app_id: EntraApplicationClientId,
        api_name: &str,
        api_link: Option<PortalTabTarget>,
        permission: &EntraConfiguredApiPermission,
    ) -> Self {
        Self {
            resource_app_id,
            api_name: api_name.to_owned(),
            api_link,
            permission_id: permission.declaration.id.to_string(),
            permission_name: permission
                .display_name
                .clone()
                .or_else(|| permission.value.clone())
                .unwrap_or_else(|| permission.declaration.id.to_string()),
            permission_value: permission.value.clone(),
            permission_type: match &permission.declaration.kind {
                EntraResourceAccessKind::Scope => "Delegated",
                EntraResourceAccessKind::Role => "Application",
                EntraResourceAccessKind::Unknown(value) => value,
            }
            .to_owned(),
        }
    }
}

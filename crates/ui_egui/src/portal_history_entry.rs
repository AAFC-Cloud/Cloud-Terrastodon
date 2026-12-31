use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure::ResourceType;
use facet::Facet;
use jiff::Timestamp;

/// A visit recorded across tabs. Azure pages can be reopened under the
/// authentication selection that was active when they were visited.
#[derive(Facet)]
pub(crate) struct PortalHistoryEntry {
    /// A tab ID is unique only during this session. Restored visits belong
    /// to All history and must not match a newly allocated tab ID.
    #[facet(skip, opaque, default)]
    pub tab: Option<PortalTabId>,
    pub target: PortalTabTarget,
    pub title: String,
    pub visited_at: Timestamp,
    pub resource_kind: Option<ResourceType>,
    pub authentication: Option<AzureBearerAuthenticationSelection>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub devops_authentication: Option<AzureDevOpsAuthSelection>,
}

impl PortalHistoryEntry {
    pub fn is_visible(&self, authentication: Option<AzureBearerAuthenticationSelection>) -> bool {
        !Self::uses_azure_authentication(&self.target) || self.authentication == authentication
    }

    pub fn uses_azure_authentication(target: &PortalTabTarget) -> bool {
        match target {
            PortalTabTarget::Page(page) => matches!(
                page,
                PortalPage::Home
                    | PortalPage::Resources
                    | PortalPage::Subscriptions
                    | PortalPage::ResourceGroups
                    | PortalPage::ManagementGroups
                    | PortalPage::StorageAccounts
                    | PortalPage::ContainerRegistries
                    | PortalPage::KeyVaults
                    | PortalPage::Tags
                    | PortalPage::Entra
                    | PortalPage::EntraUsers
                    | PortalPage::EntraGroups
                    | PortalPage::EntraAppRegistrations
                    | PortalPage::EntraMyUser
                    | PortalPage::PimEntraRoles
                    | PortalPage::PimAzureResources
            ),
            PortalTabTarget::LocalPath(_)
            | PortalTabTarget::AzureTenant(_)
            | PortalTabTarget::ThemeResource { .. }
            | PortalTabTarget::HelixServer { .. } => false,
            _ => true,
        }
    }
}

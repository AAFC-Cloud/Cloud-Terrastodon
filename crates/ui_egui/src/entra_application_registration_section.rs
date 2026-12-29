use crate::icons::devops_icon;
use crate::icons::navigation_icon;
use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_iconography::NavigationIcon;
use eframe::egui::ImageSource;
use facet::Facet;

/// A page within a specific Entra app registration.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
pub enum EntraApplicationRegistrationSection {
    Overview,
    ApiPermissions,
    CertificatesAndSecrets,
    Owners,
    AzureRoleAssignments,
    AzureDevOpsPermissions,
    Authentication,
}

impl EntraApplicationRegistrationSection {
    pub(crate) const ALL: [Self; 7] = [
        Self::Overview,
        Self::Authentication,
        Self::ApiPermissions,
        Self::CertificatesAndSecrets,
        Self::Owners,
        Self::AzureRoleAssignments,
        Self::AzureDevOpsPermissions,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::ApiPermissions => "API permissions",
            Self::CertificatesAndSecrets => "Certificates & secrets",
            Self::Owners => "Owners",
            Self::AzureRoleAssignments => "Azure role assignments",
            Self::AzureDevOpsPermissions => "Azure DevOps permissions",
            Self::Authentication => "Authentication",
        }
    }

    pub(crate) fn icon(self) -> ImageSource<'static> {
        match self {
            Self::Overview => page_icon(PortalPage::EntraAppRegistrations),
            Self::ApiPermissions => navigation_icon(NavigationIcon::ENTRA_API_PERMISSIONS),
            Self::CertificatesAndSecrets => page_icon(PortalPage::KeyVaults),
            Self::Owners => page_icon(PortalPage::EntraUsers),
            Self::AzureRoleAssignments => page_icon(PortalPage::Subscriptions),
            Self::AzureDevOpsPermissions => devops_icon(),
            Self::Authentication => page_icon(PortalPage::Entra),
        }
    }

    pub(crate) fn target(self, id: EntraApplicationObjectId) -> PortalTabTarget {
        match self {
            Self::Overview => PortalTabTarget::EntraAppRegistration(id),
            section => PortalTabTarget::EntraAppRegistrationSection { id, section },
        }
    }
}

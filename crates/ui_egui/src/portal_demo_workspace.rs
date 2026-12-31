use crate::agent_chat::AgentChat;
use crate::azure_devops_organization_picker::AzureDevOpsOrganizationPicker;
use crate::canvas::CanvasLibrary;
use crate::notebook_registry::NotebookRegistry;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_favorites::PortalFavorites;
use crate::portal_helix_content::PortalHelixContent;
use crate::portal_history::PortalHistory;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use std::collections::HashMap;

/// The regular workspace parked while a demo session is active.
pub(crate) struct PortalDemoWorkspace {
    pub executor: CloudTerrastodonExecutor,
    pub tabs: PortalTabs,
    pub history: PortalHistory,
    pub favorites: PortalFavorites,
    pub chat: AgentChat,
    pub notebooks: NotebookRegistry,
    pub canvases: CanvasLibrary,
    pub azure: PortalAzureContent,
    pub azure_tabs: HashMap<PortalTabId, PortalAzureContent>,
    pub organizations: AzureDevOpsOrganizationPicker,
    pub helix: PortalHelixContent,
}

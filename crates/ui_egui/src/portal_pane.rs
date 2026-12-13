use crate::portal_tab_id::PortalTabId;
use crate::sidebar_state::SidebarState;

/// Remembers the selected tab and sidebar collapse states independently for each pane.
pub(crate) struct PortalPane {
    pub active: PortalTabId,
    pub tabs_rail: SidebarState,
    pub resource_navigation: SidebarState,
}

impl PortalPane {
    pub fn new(active: PortalTabId) -> Self {
        Self {
            active,
            tabs_rail: SidebarState::expanded(),
            resource_navigation: SidebarState::expanded(),
        }
    }
}

use crate::portal_tab_id::PortalTabId;
use crate::sidebar_state::SidebarState;

/// Remembers the selected tab and sidebar collapse states independently for each pane.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PortalPane {
    pub active: PortalTabId,
    pub tabs_rail: SidebarState,
    pub main_navigation: SidebarState,
    pub resource_navigation: SidebarState,
}

impl PortalPane {
    #[must_use]
    pub fn new(active: PortalTabId) -> Self {
        Self {
            active,
            tabs_rail: SidebarState::expanded(),
            main_navigation: SidebarState::icons_only(),
            resource_navigation: SidebarState::expanded(),
        }
    }
}

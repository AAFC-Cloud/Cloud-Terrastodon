use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;

/// Target scope in the `Global -> Window -> Split/Tab` preference hierarchy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UiAppearanceScope {
    Global,
    Window(PortalWindowId),
    Tab(PortalTabId),
}

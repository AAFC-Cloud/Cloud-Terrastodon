use crate::portal_pane_id::PortalPaneId;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_window_id::PortalWindowId;

/// Live drop target resolved inside another OS window while dragging a tab across viewports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CrossWindowDropTarget {
    pub window: PortalWindowId,
    pub pane: PortalPaneId,
    pub side: PortalSplitSide,
    pub join: bool,
}

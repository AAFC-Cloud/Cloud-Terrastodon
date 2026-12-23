use crate::portal_pane_id::PortalPaneId;
use eframe::egui::Rect;

/// Per-frame local logical geometry recorded for one pane inside an OS window,
/// used to render live drop previews when dragging tabs across OS windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PortalWindowPaneGeometry {
    pub pane: PortalPaneId,
    pub bounds: Rect,
    pub content: Rect,
}

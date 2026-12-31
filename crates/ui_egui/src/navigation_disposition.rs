use crate::portal_pane_id::PortalPaneId;
use crate::portal_split_side::PortalSplitSide;
use eframe::egui::Pos2;
use eframe::egui::Vec2;

/// Where a submitted omnibar location will be opened.
#[derive(Clone, Copy)]
pub(crate) enum NavigationDisposition {
    Current,
    Background,
    Split(PortalSplitSide),
    Pane(PortalPaneId, Option<PortalSplitSide>),
    Window(Option<Pos2>, Vec2),
}

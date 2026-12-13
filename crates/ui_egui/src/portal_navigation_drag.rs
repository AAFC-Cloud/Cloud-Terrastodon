use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use eframe::egui::Id;
use eframe::egui::ImageSource;
use eframe::egui::Rect;

/// A navigation destination dragged from the main or resource rail to open in a split or pane.
#[derive(Clone)]
pub(crate) struct PortalNavigationDrag {
    pub target: PortalTabTarget,
    pub title: String,
    pub icon: ImageSource<'static>,
    pub source_tab: Option<PortalTabId>,
    pub reorder_page: Option<PortalPage>,
    /// Bounds of the sidebar rail the drag originated from, so slight slips inside the rail do not trigger splits.
    pub origin_rail: Option<Rect>,
}

impl PortalNavigationDrag {
    /// Context temp-data key recording which tab is currently rendering its resource sidebar.
    pub(crate) fn rendering_tab_id() -> Id {
        Id::new("portal_rendering_tab")
    }
}

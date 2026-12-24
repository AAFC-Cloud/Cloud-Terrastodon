use crate::portal_pane_id::PortalPaneId;
use crate::portal_pane_layout::PortalPaneLayout;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;
use crate::portal_window_pane_geometry::PortalWindowPaneGeometry;
use crate::sidebar_state::SidebarState;
use eframe::egui::Context;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Vec2;

/// Layout, active tab, and live screen-space viewport metrics for one OS window.
#[derive(Clone, Debug)]
pub struct PortalWindow {
    pub id: PortalWindowId,
    pub layout: PortalPaneLayout,
    pub active: PortalTabId,
    pub navigation: SidebarState,
    /// Requested screen position (logical points) when initially spawned via tear-off.
    pub initial_position: Option<Pos2>,
    /// Requested initial inner size (logical points) when initially spawned.
    pub initial_size: Vec2,
    /// Last reported OS viewport outer rectangle in logical points.
    pub outer_rect: Option<Rect>,
    /// Last reported OS viewport inner/content rectangle in logical points.
    pub inner_rect: Option<Rect>,
    /// Scale factor matching the viewport metrics so Win32 physical cursor coordinates
    /// map accurately across mixed-DPI monitors.
    pub pixels_per_point: f32,
    /// Local pane bounds recorded during the latest frame for cross-window hit-testing.
    pub pane_geometries: Vec<PortalWindowPaneGeometry>,
}

impl PortalWindow {
    pub const DEFAULT_SECONDARY_SIZE: Vec2 = Vec2::new(1080.0, 720.0);

    #[must_use]
    pub fn root(active: PortalTabId) -> Self {
        Self {
            id: PortalWindowId::ROOT,
            layout: PortalPaneLayout::Pane(PortalPaneId::default()),
            active,
            navigation: SidebarState::icons_only(),
            initial_position: None,
            initial_size: Self::DEFAULT_SECONDARY_SIZE,
            outer_rect: None,
            inner_rect: None,
            pixels_per_point: 1.0,
            pane_geometries: Vec::new(),
        }
    }

    #[must_use]
    pub fn secondary(
        id: PortalWindowId,
        pane: PortalPaneId,
        active: PortalTabId,
        initial_position: Option<Pos2>,
        initial_size: Vec2,
    ) -> Self {
        Self {
            id,
            layout: PortalPaneLayout::Pane(pane),
            active,
            navigation: SidebarState::icons_only(),
            initial_position,
            initial_size,
            outer_rect: None,
            inner_rect: None,
            pixels_per_point: 1.0,
            pane_geometries: Vec::new(),
        }
    }

    #[must_use]
    pub fn is_split(&self) -> bool {
        matches!(self.layout, PortalPaneLayout::Split { .. })
    }

    pub fn update_viewport_metrics(&mut self, ctx: &Context) {
        let (outer_rect, inner_rect) = ctx.input(|input| {
            let viewport = input.viewport();
            (viewport.outer_rect, viewport.inner_rect)
        });
        let ppp = ctx.pixels_per_point();
        if outer_rect.is_some() {
            self.outer_rect = outer_rect;
        }
        if inner_rect.is_some() {
            self.inner_rect = inner_rect;
        }
        if ppp.is_finite() && ppp > 0.0 {
            self.pixels_per_point = ppp;
        }
    }

    #[must_use]
    pub fn outer_rect_px(&self) -> Option<Rect> {
        let rect = self.outer_rect.or(self.inner_rect)?;
        let ppp = self.pixels_per_point.max(0.1);
        Some(Rect::from_min_max(rect.min * ppp, rect.max * ppp))
    }

    #[must_use]
    pub fn inner_rect_px(&self) -> Option<Rect> {
        let rect = self.inner_rect.or(self.outer_rect)?;
        let ppp = self.pixels_per_point.max(0.1);
        Some(Rect::from_min_max(rect.min * ppp, rect.max * ppp))
    }

    #[must_use]
    pub fn contains_screen_px(&self, cursor_px: Pos2, margin_pts: f32) -> bool {
        let Some(rect_px) = self.outer_rect_px() else {
            return false;
        };
        let margin_px = margin_pts * self.pixels_per_point.max(0.1);
        rect_px.expand(margin_px).contains(cursor_px)
    }

    /// Map a physical screen-space cursor position into this window's local logical coordinates
    /// when the cursor lies inside its inner content rectangle.
    #[must_use]
    pub fn screen_px_to_local(&self, cursor_px: Pos2) -> Option<Pos2> {
        let inner_px = self.inner_rect_px()?;
        if !inner_px.contains(cursor_px) {
            return None;
        }
        let ppp = self.pixels_per_point.max(0.1);
        Some(Pos2::new(
            (cursor_px.x - inner_px.min.x) / ppp,
            (cursor_px.y - inner_px.min.y) / ppp,
        ))
    }
}

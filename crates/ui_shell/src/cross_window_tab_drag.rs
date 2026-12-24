use crate::cross_window_drop_target::CrossWindowDropTarget;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_drag::PortalTabDrag;
use crate::portal_window::PortalWindow;
use crate::portal_window_id::PortalWindowId;
use eframe::egui::Pos2;
use eframe::egui::Rect;

/// Margin outside the source window's outer rect required before releasing a tab
/// tears it off into a brand-new OS window.
const TEAR_OFF_MARGIN_PTS: f32 = 16.0;

/// Active cross-OS-window tab or navigation-link drag state tracked across all open viewports.
#[derive(Clone, Debug)]
pub struct CrossWindowTabDrag {
    pub source_window: PortalWindowId,
    pub drag: Option<PortalTabDrag>,
    pub left_source_window: bool,
    pub cursor_screen_px: Option<Pos2>,
    pub hovered_target: Option<CrossWindowDropTarget>,
    pub hovered_pane_bounds: Option<Rect>,
    pub outside_all_windows: bool,
}

impl CrossWindowTabDrag {
    #[must_use]
    pub fn begin(source_window: PortalWindowId, drag: PortalTabDrag) -> Self {
        Self {
            source_window,
            drag: Some(drag),
            left_source_window: false,
            cursor_screen_px: None,
            hovered_target: None,
            hovered_pane_bounds: None,
            outside_all_windows: false,
        }
    }

    /// Begin tracking a cross-window drag initiated from a navigation link rather than an existing tab.
    #[must_use]
    pub fn begin_navigation(source_window: PortalWindowId) -> Self {
        Self {
            source_window,
            drag: None,
            left_source_window: false,
            cursor_screen_px: None,
            hovered_target: None,
            hovered_pane_bounds: None,
            outside_all_windows: false,
        }
    }

    /// Update live cross-window hit-testing from the current physical screen cursor.
    pub fn update_cursor(&mut self, windows: &[PortalWindow], cursor_px: Pos2) {
        self.cursor_screen_px = Some(cursor_px);
        let (target, bounds, outside_all) =
            resolve_drop_target(windows, self.source_window, cursor_px);
        if target.is_some() || outside_all {
            self.left_source_window = true;
        }
        self.hovered_target = target;
        self.hovered_pane_bounds = bounds;
        self.outside_all_windows = outside_all;
    }

    /// Compute the initial logical screen position for a newly torn-off OS window
    /// anchored under the physical cursor position (preserving negative multi-monitor coordinates).
    #[must_use]
    pub fn tear_off_position_points(&self, windows: &[PortalWindow]) -> Option<Pos2> {
        let cursor_px = self.cursor_screen_px?;
        let ppp = windows
            .iter()
            .find(|window| window.id == self.source_window)
            .map_or(1.0, |window| window.pixels_per_point.max(0.1));
        Some(Pos2::new(
            cursor_px.x / ppp - 140.0,
            cursor_px.y / ppp - 24.0,
        ))
    }

    /// Compute the logical screen position for the borderless floating drag-preview viewport
    /// positioned just beside the live OS cursor.
    #[must_use]
    pub fn preview_position_points(&self, windows: &[PortalWindow]) -> Option<Pos2> {
        let cursor_px = self.cursor_screen_px?;
        let ppp = windows
            .iter()
            .find(|window| window.id == self.source_window)
            .map_or(1.0, |window| window.pixels_per_point.max(0.1));
        Some(Pos2::new(
            cursor_px.x / ppp + 16.0,
            cursor_px.y / ppp + 14.0,
        ))
    }

    #[cfg(windows)]
    #[must_use]
    pub fn query_os_cursor_px() -> Option<Pos2> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let mut point = POINT { x: 0, y: 0 };
        // SAFETY: `point` is a valid stack-allocated out-parameter for `GetCursorPos`.
        let ok = unsafe { GetCursorPos(&mut point) };
        (ok != 0).then_some(Pos2::new(point.x as f32, point.y as f32))
    }

    #[cfg(not(windows))]
    #[must_use]
    pub fn query_os_cursor_px() -> Option<Pos2> {
        None
    }

    #[cfg(windows)]
    #[must_use]
    pub fn query_os_primary_button_down() -> Option<bool> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON;

        // SAFETY: `GetAsyncKeyState` is a thread-safe read-only query.
        let state = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) };
        Some((state as u16 & 0x8000) != 0)
    }

    #[cfg(not(windows))]
    #[must_use]
    pub fn query_os_primary_button_down() -> Option<bool> {
        None
    }
}

/// Hit-test `cursor_px` against every open OS window other than `source_window`.
///
/// Returns `(hovered_target, hovered_pane_bounds, outside_all_windows)`.
#[must_use]
pub fn resolve_drop_target(
    windows: &[PortalWindow],
    source_window: PortalWindowId,
    cursor_px: Pos2,
) -> (Option<CrossWindowDropTarget>, Option<Rect>, bool) {
    // Check secondary windows before root so floating/newer windows win overlap ties.
    for window in windows.iter().rev() {
        if window.id == source_window {
            continue;
        }
        let Some(local_pos) = window.screen_px_to_local(cursor_px) else {
            continue;
        };
        let geometry = window
            .pane_geometries
            .iter()
            .find(|pane| pane.bounds.contains(local_pos))
            .or_else(|| window.pane_geometries.first());
        let (pane, bounds, content) = match geometry {
            Some(geom) => (geom.pane, geom.bounds, geom.content),
            None => {
                let fallback_size = window
                    .inner_rect
                    .map_or(window.initial_size, |rect| rect.size());
                let rect = Rect::from_min_size(Pos2::ZERO, fallback_size);
                (window.layout.first_pane(), rect, rect)
            }
        };
        let join = content.shrink2(content.size() * 0.22).contains(local_pos);
        let side = PortalSplitSide::nearest(content, local_pos);
        return (
            Some(CrossWindowDropTarget {
                window: window.id,
                pane,
                side,
                join,
            }),
            Some(bounds),
            false,
        );
    }

    let inside_source = windows
        .iter()
        .find(|window| window.id == source_window)
        .is_some_and(|window| window.contains_screen_px(cursor_px, TEAR_OFF_MARGIN_PTS));
    let inside_any_other = windows
        .iter()
        .any(|window| window.id != source_window && window.contains_screen_px(cursor_px, 0.0));
    (None, None, !inside_source && !inside_any_other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_pane_id::PortalPaneId;
    use crate::portal_tab_id::PortalTabId;
    use crate::portal_window_pane_geometry::PortalWindowPaneGeometry;
    use eframe::egui::Vec2;

    fn sample_window(
        id: PortalWindowId,
        pane: PortalPaneId,
        tab: PortalTabId,
        inner_rect: Rect,
        ppp: f32,
    ) -> PortalWindow {
        let mut window = if id.is_root() {
            PortalWindow::root(tab)
        } else {
            PortalWindow::secondary(id, pane, tab, Some(inner_rect.min), inner_rect.size())
        };
        window.inner_rect = Some(inner_rect);
        window.outer_rect = Some(inner_rect.expand(8.0));
        window.pixels_per_point = ppp;
        let local = Rect::from_min_size(Pos2::ZERO, inner_rect.size());
        window.pane_geometries.push(PortalWindowPaneGeometry {
            pane,
            bounds: local,
            content: local,
        });
        window
    }

    #[test]
    fn resolves_live_cross_window_join_and_split_across_mixed_dpi_monitors() {
        let root = sample_window(
            PortalWindowId::ROOT,
            PortalPaneId(0),
            PortalTabId(0),
            Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(800.0, 600.0)),
            2.0,
        );
        let secondary = sample_window(
            PortalWindowId(1),
            PortalPaneId(1),
            PortalTabId(1),
            Rect::from_min_size(Pos2::new(2000.0, 100.0), Vec2::new(800.0, 600.0)),
            1.0,
        );
        let windows = [root, secondary];

        let (target, bounds, outside) =
            resolve_drop_target(&windows, PortalWindowId::ROOT, Pos2::new(2400.0, 400.0));
        assert!(!outside);
        assert!(bounds.is_some());
        let target = target.expect("center hover should resolve drop target");
        assert_eq!(target.window, PortalWindowId(1));
        assert_eq!(target.pane, PortalPaneId(1));
        assert!(target.join);

        let (target, _, outside) =
            resolve_drop_target(&windows, PortalWindowId::ROOT, Pos2::new(2780.0, 400.0));
        assert!(!outside);
        assert_eq!(
            target,
            Some(CrossWindowDropTarget {
                window: PortalWindowId(1),
                pane: PortalPaneId(1),
                side: PortalSplitSide::Right,
                join: false,
            })
        );

        let (target, bounds, outside) =
            resolve_drop_target(&windows, PortalWindowId::ROOT, Pos2::new(1800.0, 400.0));
        assert!(target.is_none());
        assert!(bounds.is_none());
        assert!(outside);

        let (target, _, outside) =
            resolve_drop_target(&windows, PortalWindowId::ROOT, Pos2::new(800.0, 600.0));
        assert!(target.is_none());
        assert!(!outside);

        // Verify negative left-monitor cursor positions are preserved without clamping to 0.
        let mut drag = CrossWindowTabDrag::begin_navigation(PortalWindowId::ROOT);
        drag.update_cursor(&windows, Pos2::new(-960.0, 400.0));
        assert!(drag.outside_all_windows);
        let tear_off = drag.tear_off_position_points(&windows).unwrap();
        assert!(
            tear_off.x < 0.0,
            "expected negative left-monitor X, got {tear_off:?}"
        );
        let preview = drag.preview_position_points(&windows).unwrap();
        assert!(
            preview.x < 0.0,
            "expected negative left-monitor preview X, got {preview:?}"
        );
    }
}

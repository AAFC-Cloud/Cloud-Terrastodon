use crate::sidebar_collapse_all_strip::SidebarCollapseAllStrip;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use crate::sidebar_expansion_toggle::sidebar_vertical_collapse_all_slot;
use crate::sidebar_expansion_toggle::sidebar_vertical_collapse_toggle;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Panel;
use eframe::egui::Ui;

/// Independent horizontal (labels vs icons-only) and vertical (shown vs hidden)
/// layout state for a navigation or browser tab rail.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SidebarState {
    /// Whether labels are shown beside icons while the rail is visible.
    pub expanded: bool,
    /// Whether the vertical strip is collapsed upward out of the side layout.
    pub collapsed_vertically: bool,
}

impl SidebarState {
    #[must_use]
    pub const fn expanded() -> Self {
        Self {
            expanded: true,
            collapsed_vertically: false,
        }
    }

    #[must_use]
    pub const fn icons_only() -> Self {
        Self {
            expanded: false,
            collapsed_vertically: false,
        }
    }

    /// Panel IDs are global in egui. Scope the resource rail to the containing
    /// pane and tab, independent of which page is being visited in that tab.
    pub fn show_resource<R: Default>(
        &mut self,
        ui: &mut Ui,
        label: &str,
        default_width: f32,
        frame: Frame,
        contents: impl FnOnce(&mut Ui, bool) -> R,
    ) -> R {
        let id = ui.make_persistent_id("resource-navigation");
        self.show(ui, id, label, default_width, frame, contents)
    }

    /// Keep a single resize handle across both presentations. egui remembers
    /// the expanded width separately from the icon strip and tracks the same
    /// pointer through collapse, expansion and release.
    pub fn show<R: Default>(
        &mut self,
        ui: &mut Ui,
        id: Id,
        label: &str,
        default_width: f32,
        frame: Frame,
        contents: impl FnOnce(&mut Ui, bool) -> R,
    ) -> R {
        if self.collapsed_vertically {
            return R::default();
        }
        let compact_width = 44.0_f32.min(ui.available_width());
        let max_width = (ui.available_width() * 0.62).clamp(compact_width, 320.0);
        let mut toggle = false;
        let collapse_all_active = SidebarCollapseAllStrip::is_active(ui.ctx());
        let inner_slot_height =
            (SidebarCollapseAllStrip::HEIGHT - f32::from(frame.inner_margin.bottom)).max(0.0);
        let result = Panel::show_switched(
            ui,
            &mut self.expanded,
            Panel::left(id.with("icons"))
                .exact_size(compact_width)
                .resizable(true)
                .frame(frame),
            Panel::left(id)
                .default_size(default_width.min(max_width))
                .size_range(80.0_f32.min(max_width)..=max_width)
                .resizable(true)
                .frame(frame),
            |ui, expanded| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                toggle = sidebar_expansion_toggle(ui, expanded, label);
                if collapse_all_active && inner_slot_height > 0.0 {
                    sidebar_vertical_collapse_all_slot(ui, inner_slot_height);
                }
                sidebar_vertical_collapse_toggle(ui, &mut self.collapsed_vertically, label);
                contents(ui, expanded)
            },
        );
        if collapse_all_active {
            let outer = result.response.rect;
            let strip = eframe::egui::Rect::from_min_max(
                eframe::egui::Pos2::new(
                    outer.left(),
                    (outer.bottom() - SidebarCollapseAllStrip::HEIGHT).max(outer.top()),
                ),
                outer.right_bottom(),
            );
            SidebarCollapseAllStrip::record(ui.ctx(), strip);
        }
        if toggle {
            self.expanded = !self.expanded;
            ui.ctx().request_repaint();
        }
        result.inner
    }

    #[must_use]
    pub const fn collapsed_vertically(mut self) -> Self {
        self.collapsed_vertically = true;
        self
    }

    /// Toggle between labeled and icons-only horizontal rail presentation.
    pub const fn toggle_horizontal(&mut self) {
        self.expanded = !self.expanded;
    }

    /// Toggle whether the rail is collapsed upward out of the side layout.
    pub const fn toggle_vertical(&mut self) {
        self.collapsed_vertically = !self.collapsed_vertically;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_collapse_preserves_horizontal_expansion_choice() {
        let mut expanded = SidebarState::expanded();
        expanded.toggle_vertical();
        assert!(expanded.expanded);
        assert!(expanded.collapsed_vertically);

        expanded.toggle_horizontal();
        assert!(!expanded.expanded);
        assert!(expanded.collapsed_vertically);

        expanded.toggle_vertical();
        assert!(!expanded.expanded);
        assert!(!expanded.collapsed_vertically);

        let icons_only = SidebarState::icons_only().collapsed_vertically();
        assert!(!icons_only.expanded);
        assert!(icons_only.collapsed_vertically);
    }
}

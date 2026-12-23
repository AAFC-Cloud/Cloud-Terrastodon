use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::response_tooltip::ResponseTooltip;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Painter;
use eframe::egui::Panel;
use eframe::egui::Pos2;
use eframe::egui::Sense;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;

/// Reserve a header for the horizontal expand/collapse toggle before laying out
/// the sidebar's contents.
pub(crate) fn sidebar_expansion_toggle(ui: &mut Ui, expanded: bool, label: &str) -> bool {
    Panel::top(ui.make_persistent_id("sidebar_expansion_toggle"))
        .exact_size(32.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE)
        .show(ui, |ui| {
            let (arrow, action) = if expanded {
                ("«", "Collapse")
            } else {
                ("»", "Expand")
            };
            let label = format!("{action} {label}");
            let response = ui.add_sized(ui.available_size(), Button::new(arrow).frame(false));
            response
                .widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), &label));
            response.context_menu(PortalNavigationPreferences::split_settings);
            response.tooltip_above(label).clicked()
        })
        .inner
}

/// Reserve a footer for the upward vertical-collapse toggle before laying out
/// the sidebar's scrollable items.
pub(crate) fn sidebar_vertical_collapse_toggle(
    ui: &mut Ui,
    collapsed_vertically: &mut bool,
    label: &str,
) {
    Panel::bottom(ui.make_persistent_id("sidebar_vertical_collapse_toggle"))
        .exact_size(28.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE)
        .show(ui, |ui| {
            let tooltip = format!("Collapse {label} vertically");
            let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
            response
                .widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), &tooltip));
            let visuals = ui.style().interact(&response);
            if response.hovered() || response.is_pointer_button_down_on() {
                ui.painter()
                    .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
            }
            if response.has_focus() {
                ui.painter().rect_stroke(
                    rect.shrink(1.0),
                    visuals.corner_radius,
                    visuals.fg_stroke,
                    StrokeKind::Inside,
                );
            }
            paint_double_chevron(
                ui.painter(),
                rect.center(),
                -1.0,
                Stroke::new(1.5, visuals.fg_stroke.color),
            );
            if response
                .on_hover_cursor(CursorIcon::PointingHand)
                .tooltip_above(tooltip)
                .clicked()
            {
                *collapsed_vertically = true;
                ui.ctx().request_repaint();
            }
        });
}

/// Compact downward-chevron button shown in the top-left header/breadcrumb area
/// when a rail has been collapsed vertically out of the side layout.
pub(crate) fn sidebar_vertical_expand_button(
    ui: &mut Ui,
    collapsed_vertically: &mut bool,
    label: &str,
    tinted: bool,
) {
    let tooltip = format!("Show {label}");
    let (rect, response) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), &tooltip));
    let visuals = ui.style().interact(&response);
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        Some(visuals.weak_bg_fill)
    } else if tinted {
        Some(UiThemeColors::subtle_hover_fill(ui.visuals()))
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            4.0,
            visuals.fg_stroke,
            eframe::egui::StrokeKind::Inside,
        );
    }
    paint_double_chevron(
        ui.painter(),
        rect.center(),
        1.0,
        Stroke::new(1.5, visuals.fg_stroke.color),
    );
    if response
        .on_hover_cursor(CursorIcon::PointingHand)
        .tooltip_above(tooltip)
        .clicked()
    {
        *collapsed_vertically = false;
        ui.ctx().request_repaint();
    }
}

fn paint_double_chevron(painter: &Painter, center: Pos2, direction: f32, stroke: Stroke) {
    for offset in [-2.25_f32, 2.25_f32] {
        let base_y = center.y + offset;
        let tip_y = base_y + 3.25 * direction;
        let wing_y = base_y - 0.75 * direction;
        painter.add(Shape::line(
            vec![
                Pos2::new(center.x - 4.0, wing_y),
                Pos2::new(center.x, tip_y),
                Pos2::new(center.x + 4.0, wing_y),
            ],
            stroke,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar_state::SidebarState;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Id;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;

    #[test]
    fn vertical_collapse_and_expand_buttons_preserve_horizontal_expansion() {
        let context = Context::default();
        context.enable_accesskit();
        let mut sidebar = SidebarState::icons_only();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 240.0));
        let draw = |sidebar: &mut SidebarState, events| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    if sidebar.collapsed_vertically {
                        sidebar_vertical_expand_button(
                            ui,
                            &mut sidebar.collapsed_vertically,
                            "browser tabs",
                            true,
                        );
                    } else {
                        sidebar.show(
                            ui,
                            Id::new("test-sidebar"),
                            "browser tabs",
                            188.0,
                            Frame::NONE,
                            |_, _| {},
                        );
                    }
                },
            );
            output.textures_delta.clear();
            output
        };

        let frame = draw(&mut sidebar, Vec::new());
        let tree = frame.platform_output.accesskit_update.unwrap();
        let (collapse_id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Collapse browser tabs vertically"))
            .expect("vertical collapse toggle should be visible");
        draw(
            &mut sidebar,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *collapse_id,
                data: None,
            })],
        );
        assert!(sidebar.collapsed_vertically);
        assert!(!sidebar.expanded);

        let collapsed_frame = draw(&mut sidebar, Vec::new());
        let tree = collapsed_frame.platform_output.accesskit_update.unwrap();
        let (expand_id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Show browser tabs"))
            .expect("vertical expand button should be visible when collapsed");
        draw(
            &mut sidebar,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *expand_id,
                data: None,
            })],
        );
        assert!(!sidebar.collapsed_vertically);
        assert!(!sidebar.expanded);
    }
}

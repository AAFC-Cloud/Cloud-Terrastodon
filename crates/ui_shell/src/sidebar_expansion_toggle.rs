use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_theme_resource::ShellThemeResource;
use crate::sidebar_state::SidebarState;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Painter;
use eframe::egui::Panel;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Sense;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;

/// Reserve a header for the horizontal expand/collapse toggle before laying out
/// the sidebar's contents.
pub fn sidebar_expansion_toggle(ui: &mut Ui, expanded: bool, label: &str) -> bool {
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
pub fn sidebar_vertical_collapse_toggle(ui: &mut Ui, collapsed_vertically: &mut bool, label: &str) {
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

/// Reserve the bottom strip inside an active navigation rail so [`PortalShell`]
/// can paint one wide Collapse All button directly beneath all visible rails'
/// individual vertical-collapse toggles.
pub(crate) fn sidebar_vertical_collapse_all_slot(ui: &mut Ui, height: f32) {
    Panel::bottom(ui.make_persistent_id("sidebar_vertical_collapse_all_slot"))
        .exact_size(height)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE)
        .show(ui, |_| {});
}

/// Paint one wide Collapse All button resting directly beneath the individual
/// vertical-collapse toggles of all currently expanded collapsible navigation rails.
pub(crate) fn sidebar_vertical_collapse_all_button(ui: &mut Ui, rect: Rect) -> bool {
    const LABEL: &str = "Collapse all navigation rails vertically";
    let mut bar = ui.new_child(
        UiBuilder::new()
            .id_salt("sidebar_collapse_all")
            .max_rect(rect),
    );
    let (allocated, response) = bar.allocate_exact_size(rect.size(), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, bar.is_enabled(), LABEL));
    let visuals = bar.style().interact(&response);
    let palette = ShellThemeResource::active(&bar).palette;
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        visuals.weak_bg_fill
    } else {
        palette.sidebar_color()
    };
    bar.painter().rect_filled(allocated, 0.0, fill);
    bar.painter().hline(
        allocated.x_range(),
        allocated.top(),
        Stroke::new(1.0, palette.line_color()),
    );
    if response.has_focus() {
        bar.painter().rect_stroke(
            allocated.shrink(1.0),
            visuals.corner_radius,
            visuals.fg_stroke,
            StrokeKind::Inside,
        );
    }
    paint_capped_double_chevron(
        bar.painter(),
        allocated.center(),
        -1.0,
        Stroke::new(1.5, visuals.fg_stroke.color),
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .tooltip_above(LABEL)
        .clicked()
}

/// Compact downward-chevron button shown in the top-left header/breadcrumb area
/// when a rail has been collapsed vertically out of the side layout.
pub fn sidebar_vertical_expand_button(
    ui: &mut Ui,
    collapsed_vertically: &mut bool,
    label: &str,
    tinted: bool,
) {
    let _ = sidebar_vertical_expand_button_sized(
        ui,
        collapsed_vertically,
        label,
        tinted,
        Vec2::new(26.0, 26.0),
    );
}

/// Show top-left vertical expand controls for collapsed navigation rails.
///
/// When two or more rails are collapsed, renders one wide Expand All button
/// directly above the individual per-rail expand buttons so all collapsed rails
/// can be restored in a single click. Returns whether any rail changed state.
pub fn show_vertical_expand_controls(
    ui: &mut Ui,
    tabs_rail: &mut SidebarState,
    main_navigation: &mut SidebarState,
    mut resource_navigation: Option<&mut SidebarState>,
) -> bool {
    let tabs_collapsed = tabs_rail.collapsed_vertically;
    let main_collapsed = main_navigation.collapsed_vertically;
    let resource_collapsed = resource_navigation
        .as_deref()
        .is_some_and(|sidebar| sidebar.collapsed_vertically);
    let collapsed_count =
        usize::from(tabs_collapsed) + usize::from(main_collapsed) + usize::from(resource_collapsed);
    if collapsed_count == 0 {
        return false;
    }

    let mut changed = false;
    if collapsed_count >= 2 {
        const BUTTON_WIDTH: f32 = 26.0;
        const BUTTON_GAP: f32 = 2.0;
        let wide_width =
            collapsed_count as f32 * BUTTON_WIDTH + (collapsed_count - 1) as f32 * BUTTON_GAP;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if sidebar_vertical_expand_all_button(ui, Vec2::new(wide_width, 18.0)) {
                tabs_rail.collapsed_vertically = false;
                main_navigation.collapsed_vertically = false;
                if let Some(resource) = resource_navigation.as_deref_mut() {
                    resource.collapsed_vertically = false;
                }
                changed = true;
                ui.ctx().request_repaint();
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = BUTTON_GAP;
                let size = Vec2::new(BUTTON_WIDTH, 22.0);
                if tabs_collapsed {
                    changed |= sidebar_vertical_expand_button_sized(
                        ui,
                        &mut tabs_rail.collapsed_vertically,
                        "browser tabs",
                        true,
                        size,
                    );
                }
                if main_collapsed {
                    changed |= sidebar_vertical_expand_button_sized(
                        ui,
                        &mut main_navigation.collapsed_vertically,
                        "main navigation",
                        false,
                        size,
                    );
                }
                if resource_collapsed && let Some(resource) = resource_navigation {
                    changed |= sidebar_vertical_expand_button_sized(
                        ui,
                        &mut resource.collapsed_vertically,
                        "section navigation",
                        false,
                        size,
                    );
                }
            });
        });
    } else {
        let size = Vec2::new(26.0, 26.0);
        if tabs_collapsed {
            changed |= sidebar_vertical_expand_button_sized(
                ui,
                &mut tabs_rail.collapsed_vertically,
                "browser tabs",
                true,
                size,
            );
        }
        if main_collapsed {
            changed |= sidebar_vertical_expand_button_sized(
                ui,
                &mut main_navigation.collapsed_vertically,
                "main navigation",
                false,
                size,
            );
        }
        if resource_collapsed && let Some(resource) = resource_navigation {
            changed |= sidebar_vertical_expand_button_sized(
                ui,
                &mut resource.collapsed_vertically,
                "section navigation",
                false,
                size,
            );
        }
    }
    changed
}

fn sidebar_vertical_expand_all_button(ui: &mut Ui, size: Vec2) -> bool {
    const LABEL: &str = "Expand all navigation rails";
    const TOOLTIP: &str = "Expand all collapsed navigation rails";
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), LABEL));
    let visuals = ui.style().interact(&response);
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        visuals.weak_bg_fill
    } else {
        UiThemeColors::subtle_hover_fill(ui.visuals())
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 4.0, visuals.fg_stroke, StrokeKind::Inside);
    }
    paint_capped_double_chevron(
        ui.painter(),
        rect.center(),
        1.0,
        Stroke::new(1.5, visuals.fg_stroke.color),
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .tooltip_above(TOOLTIP)
        .clicked()
}

fn sidebar_vertical_expand_button_sized(
    ui: &mut Ui,
    collapsed_vertically: &mut bool,
    label: &str,
    tinted: bool,
    size: Vec2,
) -> bool {
    let tooltip = format!("Show {label}");
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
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
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 4.0, visuals.fg_stroke, StrokeKind::Inside);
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
        return true;
    }
    false
}

fn paint_capped_double_chevron(painter: &Painter, center: Pos2, direction: f32, stroke: Stroke) {
    let cap_y = center.y + 4.75 * direction;
    painter.hline(center.x - 5.5..=center.x + 5.5, cap_y, stroke);
    paint_double_chevron(
        painter,
        Pos2::new(center.x, center.y - 1.25 * direction),
        direction,
        stroke,
    );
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

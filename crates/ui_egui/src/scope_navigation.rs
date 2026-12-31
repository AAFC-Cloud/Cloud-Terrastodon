use crate::icons::ACCESS_CONTROL_ICON;
use crate::icons::ACTIVITY_LOG_ICON;
use crate::icons::BUDGETS_ICON;
use crate::icons::COST_ALERTS_ICON;
use crate::icons::COST_ANALYSIS_ICON;
use crate::icons::INVOICES_ICON;
use crate::icons::STORAGE_EXPLORER_ICON;
use crate::icons::TAG_ICON;
use crate::icons::networking_icon;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_scope_view::PortalScopeView;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::sidebar_state::SidebarState;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Frame;
use eframe::egui::Image;
use eframe::egui::ImageSource;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;

pub(crate) fn scope_navigation(
    ui: &mut Ui,
    scope: &PortalResourceScope,
    current: Option<PortalScopeView>,
    sidebar: &mut SidebarState,
    overview_icon: ImageSource<'static>,
) -> Option<PortalTabOpen> {
    sidebar.show_resource(
        ui,
        "resource navigation",
        174.0,
        Frame::new().fill(UiThemeColors::central_panel_fill(ui.visuals())),
        |ui, show_labels| {
            let mut destination = navigation_tile(
                ui,
                "Overview",
                overview_icon,
                current.is_none(),
                show_labels,
                || scope.overview(),
            );
            for (view, icon) in [
                (PortalScopeView::ActivityLog, ACTIVITY_LOG_ICON),
                (PortalScopeView::AccessControl, ACCESS_CONTROL_ICON),
                (PortalScopeView::Tags, TAG_ICON),
                (PortalScopeView::StorageExplorer, STORAGE_EXPLORER_ICON),
                (PortalScopeView::Networking, networking_icon()),
            ] {
                if !view.supports_scope(scope) {
                    continue;
                }
                if let Some(open) = navigation_tile(
                    ui,
                    view.label(),
                    icon,
                    current == Some(view),
                    show_labels,
                    || PortalTabTarget::ScopeView {
                        scope: scope.clone(),
                        view,
                    },
                ) {
                    destination = Some(open);
                }
            }

            let cost_views = [
                (PortalScopeView::CostAnalysis, COST_ANALYSIS_ICON),
                (PortalScopeView::CostAlerts, COST_ALERTS_ICON),
                (PortalScopeView::Budgets, BUDGETS_ICON),
                (PortalScopeView::Invoices, INVOICES_ICON),
            ];
            let has_cost_views = cost_views
                .iter()
                .any(|(view, _)| view.supports_scope(scope));
            if has_cost_views {
                ui.add_space(6.0);
                let (_, divider_rect) = ui.allocate_space(Vec2::new(ui.available_width(), 2.0));
                ui.painter().hline(
                    divider_rect.x_range(),
                    divider_rect.center().y,
                    Stroke::new(1.0, UiThemeColors::subtle_border_color(ui.visuals())),
                );
                if show_labels {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(RichText::new("Cost Management").small().strong().weak());
                    });
                    ui.add_space(2.0);
                } else {
                    ui.add_space(4.0);
                }
                for (view, icon) in cost_views {
                    if !view.supports_scope(scope) {
                        continue;
                    }
                    if let Some(open) = navigation_tile(
                        ui,
                        view.label(),
                        icon,
                        current == Some(view),
                        show_labels,
                        || PortalTabTarget::ScopeView {
                            scope: scope.clone(),
                            view,
                        },
                    ) {
                        destination = Some(open);
                    }
                }
            }
            destination
        },
    )
}

pub(crate) fn navigation_tile(
    ui: &mut Ui,
    title: &str,
    icon: ImageSource<'static>,
    selected: bool,
    show_label: bool,
    target: impl FnOnce() -> PortalTabTarget,
) -> Option<PortalTabOpen> {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 34.0),
        Sense::click_and_drag(),
    );
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            title,
        )
    });

    let painter = ui.painter().with_clip_rect(rect);
    let hovered = response.hovered() || response.is_pointer_button_down_on();
    if let Some(fill) = UiThemeColors::navigation_tile_fill(ui.visuals(), selected, hovered) {
        painter.rect_filled(rect, 0.0, fill);
    }
    let accent = Color32::from_rgb(0, 120, 212);
    if selected {
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            0.0,
            accent,
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(2.0),
            0.0,
            Stroke::new(1.0, accent),
            StrokeKind::Inside,
        );
    }

    let icon_center = if show_label {
        rect.left_center() + Vec2::new(19.0, 0.0)
    } else {
        rect.center()
    };
    Image::new(icon.clone()).paint_at(ui, Rect::from_center_size(icon_center, Vec2::splat(18.0)));
    if show_label {
        painter.text(
            rect.left_center() + Vec2::new(36.0, 0.0),
            Align2::LEFT_CENTER,
            title,
            TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
        );
    }
    let response = if DragAndDrop::has_any_payload(ui.ctx()) {
        response
    } else {
        response.tooltip_above(title)
    };
    PortalTabOpen::from_navigation_item(&response, target, |drag| {
        drag.title = title.to_owned();
        drag.icon = icon;
        drag.origin = ui.clip_rect();
    })
    .filter(|open| {
        !selected
            || matches!(
                open,
                PortalTabOpen::Background(_) | PortalTabOpen::Split { .. }
            )
    })
}

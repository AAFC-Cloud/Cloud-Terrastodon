use crate::portal_route::PortalRoute;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_icon::ShellIcon;
use crate::shell_tab_open::ShellTabOpen;
use crate::shell_theme_resource::ShellThemeResource;
use eframe::egui::Align2;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Rect;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;

/// Render a Resource Navigation tile supporting click, middle/Ctrl-click,
/// right-click split menu, and drag-to-workspace splitting.
pub fn navigation_tile<R: PortalRoute + Send + Sync>(
    ui: &mut Ui,
    title: &str,
    icon: ShellIcon,
    selected: bool,
    show_label: bool,
    target: impl FnOnce() -> R,
) -> Option<ShellTabOpen<R>> {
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

    let palette = ShellThemeResource::active(ui).palette;
    let painter = ui.painter().with_clip_rect(rect);
    let hovered = response.hovered() || response.is_pointer_button_down_on();
    let fill = match (selected, hovered) {
        (false, false) => None,
        (false, true) => Some(palette.hover_color()),
        (true, false) => Some(palette.selected_color()),
        (true, true) => Some(palette.selected_color()),
    };
    if let Some(fill) = fill {
        painter.rect_filled(rect, 0.0, fill);
    }
    let accent = palette.accent_color();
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
    let tint = if selected {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };
    icon.paint_at(
        ui,
        Rect::from_center_size(icon_center, Vec2::splat(18.0)),
        tint,
    );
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
    ShellTabOpen::from_navigation_item(&response, target, |drag| {
        drag.title = title.to_owned();
        drag.icon = icon;
        drag.origin = ui.clip_rect();
    })
    .filter(|open| {
        !selected
            || matches!(
                open,
                ShellTabOpen::Background(_) | ShellTabOpen::Split { .. }
            )
    })
}

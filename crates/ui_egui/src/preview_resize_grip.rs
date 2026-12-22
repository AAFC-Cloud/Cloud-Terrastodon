use crate::response_tooltip::ResponseTooltip;
use eframe::egui::CursorIcon;
use eframe::egui::Id;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::vec2;
use std::ops::RangeInclusive;

/// Draw a preview's vertical handle and store the height chosen by the user.
pub(crate) fn show_preview_resize_grip(
    ui: &mut Ui,
    id: Id,
    grip_salt: &'static str,
    height: f32,
    limits: RangeInclusive<f32>,
    tooltip: &str,
) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 10.0));
    let grip = ui.interact(rect, id.with(grip_salt), Sense::drag());
    let stroke = ui.style().interact(&grip).fg_stroke;
    ui.painter().hline(
        rect.center().x - 14.0..=rect.center().x + 14.0,
        rect.center().y,
        stroke,
    );
    let grip = grip
        .on_hover_and_drag_cursor(CursorIcon::ResizeVertical)
        .tooltip_above(tooltip);
    if grip.dragged() {
        let height = (height + grip.drag_delta().y).clamp(*limits.start(), *limits.end());
        ui.data_mut(|data| data.insert_temp(id, height));
        ui.request_repaint();
    }
}

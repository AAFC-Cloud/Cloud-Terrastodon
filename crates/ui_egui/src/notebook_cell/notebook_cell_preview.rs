use crate::preview_resize_grip::show_preview_resize_grip;
use eframe::egui::Id;
use eframe::egui::Ui;

/// Lay out a notebook preview using the cell's saved height, if it has been resized.
pub(super) fn show_cell_preview<R>(
    ui: &mut Ui,
    resize_id: Id,
    grip_salt: &'static str,
    default_height: f32,
    tooltip: &str,
    show: impl FnOnce(&mut Ui, f32) -> R,
) -> R {
    const MIN_HEIGHT: f32 = 100.0;
    let manual_height = ui.data(|data| data.get_temp::<f32>(resize_id));
    let max_height = ui.ctx().content_rect().height().max(MIN_HEIGHT);
    let height = manual_height
        .unwrap_or(default_height)
        .clamp(MIN_HEIGHT, max_height);
    let preview = ui.scope(|ui| {
        // egui measures minimum height from the current cursor. Reserve it
        // at the top so the preview occupies that space as it is drawn.
        if manual_height.is_some() {
            ui.set_min_height(height);
        }
        show(ui, height)
    });
    // Start a first drag from the measured size of a compact preview.
    let drag_height = if manual_height.is_some() {
        height
    } else {
        preview.response.rect.height().min(height)
    };
    show_preview_resize_grip(
        ui,
        resize_id,
        grip_salt,
        drag_height,
        MIN_HEIGHT..=max_height,
        tooltip,
    );
    preview.inner
}

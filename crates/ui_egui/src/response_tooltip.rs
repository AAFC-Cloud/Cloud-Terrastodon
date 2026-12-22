use eframe::egui::Label;
use eframe::egui::RectAlign;
use eframe::egui::Response;
use eframe::egui::Tooltip;
use eframe::egui::Ui;
use eframe::egui::WidgetText;

/// Anchor help above the control to keep it clear of the system cursor.
/// egui still handles hover timing, popup suppression and stacked tooltips.
pub(crate) trait ResponseTooltip {
    fn tooltip_above(self, text: impl Into<WidgetText>) -> Self;
    fn disabled_tooltip_above(self, text: impl Into<WidgetText>) -> Self;
    fn tooltip_ui_above(self, contents: impl FnOnce(&mut Ui)) -> Self;
}

impl ResponseTooltip for Response {
    fn tooltip_above(self, text: impl Into<WidgetText>) -> Self {
        self.tooltip_ui_above(|ui| tooltip_text(ui, text))
    }

    fn disabled_tooltip_above(self, text: impl Into<WidgetText>) -> Self {
        above(Tooltip::for_disabled(&self)).show(|ui| tooltip_text(ui, text));
        self
    }

    fn tooltip_ui_above(self, contents: impl FnOnce(&mut Ui)) -> Self {
        above(Tooltip::for_enabled(&self)).show(contents);
        self
    }
}

fn above(mut tooltip: Tooltip<'_>) -> Tooltip<'_> {
    tooltip.popup = tooltip
        .popup
        .align(RectAlign::TOP_START)
        .align_alternatives(&[
            RectAlign::TOP_END,
            RectAlign::TOP,
            RectAlign::RIGHT_START,
            RectAlign::LEFT_START,
            RectAlign::BOTTOM_START,
            RectAlign::BOTTOM_END,
        ]);
    tooltip
}

fn tooltip_text(ui: &mut Ui, text: impl Into<WidgetText>) {
    ui.set_max_width(ui.spacing().tooltip_width);
    ui.add(Label::new(text));
}

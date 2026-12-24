use crate::reflected_value::ReflectedValue;
use eframe::egui::Ui;

/// Content displayed beneath an expanded reflected table row.
pub trait ReflectedTableRowDetails<'row, O = ()> {
    fn height(&self, row: ReflectedValue<'row>) -> f32;

    fn show(&mut self, ui: &mut Ui, row: ReflectedValue<'row>, height: f32) -> Option<O>;
}

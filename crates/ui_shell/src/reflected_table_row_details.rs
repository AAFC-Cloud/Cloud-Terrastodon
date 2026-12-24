use crate::reflected_value::ReflectedValue;
use eframe::egui::Ui;

/// Content displayed beneath an expanded reflected table row.
pub trait ReflectedTableRowDetails<'row, O = ()> {
    fn height(&self, row: ReflectedValue<'row>) -> f32;

    fn show(&mut self, ui: &mut Ui, row: ReflectedValue<'row>, height: f32) -> Option<O>;

    /// Optional reflected object to expose in the expanded row's `Rich` (nested table)
    /// and `JSON` format views alongside the custom `Summary` panel.
    fn inspectable_value(&self, _row: ReflectedValue<'row>) -> Option<ReflectedValue<'row>> {
        None
    }

    /// True when `show` provides a distinct summary panel in addition to `Rich` / `JSON`.
    fn has_custom_summary(&self) -> bool {
        true
    }
}

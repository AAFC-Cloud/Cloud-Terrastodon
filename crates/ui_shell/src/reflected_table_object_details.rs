use crate::reflected_object_inspector::ReflectedObjectInspector;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use eframe::egui::Ui;

/// Built-in expandable row details backed by [`ReflectedObjectInspector`],
/// rendering any reflected table row as an Azure-style recursive `Column | Data type | Value`
/// table or pretty-printed redacted JSON.
#[derive(Debug, Default)]
pub struct ReflectedTableObjectDetails;

impl<'row, O> ReflectedTableRowDetails<'row, O> for ReflectedTableObjectDetails {
    fn height(&self, _row: ReflectedValue<'row>) -> f32 {
        160.0
    }

    fn show(&mut self, ui: &mut Ui, row: ReflectedValue<'row>, height: f32) -> Option<O> {
        let inspector_id = ui.id().with("object-inspector");
        let table_id = ui.id().with("object-format-scope");
        let format = ReflectedObjectInspector::show_format_bar(ui, table_id, false, row);
        ReflectedObjectInspector::show_body(
            ui,
            inspector_id,
            row,
            format,
            (height - 28.0).max(56.0),
        );
        None
    }

    fn inspectable_value(&self, row: ReflectedValue<'row>) -> Option<ReflectedValue<'row>> {
        Some(row)
    }

    fn has_custom_summary(&self) -> bool {
        false
    }
}

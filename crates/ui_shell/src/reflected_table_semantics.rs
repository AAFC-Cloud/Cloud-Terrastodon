use crate::reflected_table_link::ReflectedTableLink;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value_presentation::ReflectedValuePresentation;
use eframe::egui::Id;
use eframe::egui::Ui;
use jiff::Timestamp;

/// Domain-specific value formatting, sorting, default navigation, and cell rendering
/// for a [`crate::reflected_table::ReflectedTable`].
pub trait ReflectedTableSemantics<O: ReflectedTableLink> {
    fn table_text(&self, value: ReflectedValue<'_>) -> Option<String> {
        value.table_text()
    }

    /// Format a cell value using an explicit column [`ReflectedValuePresentation`].
    fn table_text_with_presentation(
        &self,
        value: ReflectedValue<'_>,
        presentation: ReflectedValuePresentation,
        column_default: ReflectedValuePresentation,
        now: Timestamp,
    ) -> Option<String> {
        let effective = presentation.resolve(column_default);
        if effective == ReflectedValuePresentation::Full
            && let Some(expanded) = self.shape_expanded_text(value)
        {
            return Some(expanded);
        }
        presentation
            .format_value(value, column_default, now)
            .or_else(|| self.table_text(value))
    }

    fn table_sort_key(&self, value: ReflectedValue<'_>) -> (Option<i128>, String) {
        value.table_sort_key()
    }

    fn default_navigation(&self, _value: ReflectedValue<'_>) -> Option<O> {
        None
    }

    fn shape_label(&self, _value: ReflectedValue<'_>) -> Option<String> {
        None
    }

    fn shape_expanded_text(&self, _value: ReflectedValue<'_>) -> Option<String> {
        None
    }

    /// Return `Some(navigation)` when a custom shape renderer handled the cell,
    /// or `None` to fall back to standard text/link rendering.
    fn show_shape_cell(
        &self,
        _ui: &mut Ui,
        _cell_id: Id,
        _row: ReflectedValue<'_>,
        _cell: ReflectedValue<'_>,
    ) -> Option<Option<O>> {
        None
    }

    fn show_compound_inspector(&self, ui: &mut Ui, value: ReflectedValue<'_>) {
        value.show_generic_tree(ui);
    }
}

use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use eframe::egui::Rect;
use eframe::egui::Ui;

/// Stateful cell rendering and whole-row interaction hooks for a
/// [`crate::reflected_table::ReflectedTable`].
///
/// Implement this trait when a table needs mutable host state while drawing cells
/// (for example, lazy thumbnail textures or preview popups) or whole-row click,
/// drag, and context-menu behavior spanning rich cells.
pub trait ReflectedTableCellRenderer<'row, O = ()> {
    /// Receive the displayed row order for keyboard navigation after applying
    /// filters, sorting and grouping. A move relative to another row requires
    /// source order and a complete view of the underlying collection.
    fn row_order(
        &mut self,
        _rows: &mut dyn Iterator<Item = ReflectedValue<'row>>,
        _source_order: bool,
    ) {
    }

    /// Render a custom cell for `column` on `row`.
    ///
    /// Return `Some(navigation)` when this renderer painted the cell (with `Some(open)`
    /// if the interaction triggered navigation), or `None` to fall back to the table's
    /// default reflected cell rendering.
    fn show_cell(
        &mut self,
        _ui: &mut Ui,
        _column: &ReflectedTableColumn<O>,
        _row: ReflectedValue<'row>,
    ) -> Option<Option<O>> {
        None
    }

    /// Invoked once per visible row after the table body finishes laying out its cells,
    /// receiving the clipped union `row_rect` of that row's data columns.
    ///
    /// Running outside `egui_extras::TableBody` lets callers register a single stable
    /// row hit target for click, middle-click, drag-and-drop, and hover previews without
    /// clashing with inner cell widget IDs.
    fn after_row(
        &mut self,
        _ui: &mut Ui,
        _row: ReflectedValue<'row>,
        _row_rect: Rect,
    ) -> Option<O> {
        None
    }
}

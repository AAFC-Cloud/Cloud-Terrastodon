use eframe::egui::Id;

/// Drag-and-drop payload carried while dragging a table column header to reorder it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TableColumnHeaderDrag {
    pub table_id: Id,
    pub key: String,
    pub label: String,
}

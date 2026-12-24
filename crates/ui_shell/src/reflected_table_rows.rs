use crate::reflected_table_group_heading::ReflectedTableGroupHeading;
use crate::reflected_table_sort::ReflectedTableSort;
use eframe::egui::Id;

/// Visible row indices and group headings for a stable source inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReflectedTableRows {
    pub sort: ReflectedTableSort,
    pub indices: Vec<(Id, usize)>,
    pub headings: Vec<ReflectedTableGroupHeading>,
    pub shown: usize,
}

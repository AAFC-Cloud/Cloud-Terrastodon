use eframe::egui::Id;

/// Source row metadata and precomputed sort key fed into
/// [`crate::reflected_table_tree::ReflectedTableTree::build`].
#[derive(Clone, Debug)]
pub struct ReflectedTableTreeEntry {
    pub row_index: usize,
    pub id: Id,
    pub key: String,
    pub parent_key: Option<String>,
    pub is_group: bool,
    pub matched: bool,
    pub sort_key: Option<(Option<i128>, String)>,
    pub arrival_ordinal: Option<usize>,
}

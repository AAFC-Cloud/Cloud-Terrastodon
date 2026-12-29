/// Hierarchical parent-child topology contract for
/// [`crate::reflected_table::ReflectedTable::show_explorable_tree`].
///
/// Maps domain rows to stable node keys, optional parent keys, optional folder/group
/// classification, and any context-only ancestor rows fetched outside the primary inventory.
pub struct ReflectedTableHierarchy<'a, T> {
    /// Column field in which tree indentation, guide lines, and expand/collapse chevrons render.
    pub tree_column_field: &'static str,
    key_of: &'a dyn Fn(&T) -> String,
    parent_key_of: &'a dyn Fn(&T) -> Option<String>,
    is_group: Option<&'a dyn Fn(&T) -> bool>,
    /// Keep folder/group rows sorted before non-group siblings regardless of sort direction.
    pub folders_first: bool,
    /// Number of tree layers auto-expanded on first render before user changes are persisted.
    pub initially_expanded_layers: usize,
    ancestors: &'a [T],
}

impl<'a, T> ReflectedTableHierarchy<'a, T> {
    /// Define parent-child relationships rendered in `tree_column_field`.
    #[must_use]
    pub fn new(
        tree_column_field: &'static str,
        key_of: &'a dyn Fn(&T) -> String,
        parent_key_of: &'a dyn Fn(&T) -> Option<String>,
    ) -> Self {
        Self {
            tree_column_field,
            key_of,
            parent_key_of,
            is_group: None,
            folders_first: false,
            initially_expanded_layers: 0,
            ancestors: &[],
        }
    }

    /// Classify synthetic folder or container rows so they can sort ahead of leaf rows.
    #[must_use]
    pub fn with_group_predicate(mut self, is_group: &'a dyn Fn(&T) -> bool) -> Self {
        self.is_group = Some(is_group);
        self
    }

    /// Keep group/folder rows before non-group siblings in both ascending and descending sorts.
    #[must_use]
    pub const fn folders_first(mut self) -> Self {
        self.folders_first = true;
        self
    }

    /// Expand the top `layers` tree levels on first view before saving user expansion changes.
    #[must_use]
    pub const fn initially_expanded_layers(mut self, layers: usize) -> Self {
        self.initially_expanded_layers = layers;
        self
    }

    /// Supply extra ancestor rows shown muted for ancestry context when referenced by primary rows.
    #[must_use]
    pub const fn with_ancestors(mut self, ancestors: &'a [T]) -> Self {
        self.ancestors = ancestors;
        self
    }

    #[must_use]
    pub fn key_of(&self, row: &T) -> String {
        (self.key_of)(row)
    }

    #[must_use]
    pub fn parent_key_of(&self, row: &T) -> Option<String> {
        (self.parent_key_of)(row)
    }

    #[must_use]
    pub fn is_group(&self, row: &T) -> bool {
        self.is_group.is_some_and(|predicate| predicate(row))
    }

    #[must_use]
    pub const fn ancestors(&self) -> &'a [T] {
        self.ancestors
    }
}

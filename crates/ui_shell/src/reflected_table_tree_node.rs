use eframe::egui::Id;

/// One flattened visible row in a hierarchical [`crate::reflected_table::ReflectedTable`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReflectedTableTreeNode {
    /// Index into the combined source rows (primary rows followed by any extra ancestors).
    pub row_index: usize,
    /// Stable node key persisted in [`crate::reflected_table_tree_state::ReflectedTableTreeState`].
    pub key: String,
    /// Stable egui identity for selection, hover tracking, and row inspection.
    pub id: Id,
    /// Zero-based nesting depth (`0` for root rows).
    pub depth: usize,
    /// Whether this node has at least one visible child in the current filtered tree.
    pub has_children: bool,
    /// `true` when this node did not match the active search or filters (or was supplied
    /// solely as an ancestor) and is displayed muted to preserve ancestry context.
    /// Context rows are excluded from select-all and Shift-range selection.
    pub is_context: bool,
    /// `true` when this node represents a folder or synthetic container group.
    pub is_group: bool,
    /// For each ancestor column `0..depth.saturating_sub(1)`, whether that ancestor still
    /// has following siblings below this row so a vertical guide line should be drawn.
    pub ancestor_continuations: Vec<bool>,
    /// `true` when this node is the last visible sibling under its parent.
    pub is_last_sibling: bool,
}

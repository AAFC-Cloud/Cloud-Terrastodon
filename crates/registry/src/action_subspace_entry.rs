use crate::ActionSubspaceRef;
use crate::Effect;

/// Reflected metadata and one-layer-deep specification for one action subspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSubspaceEntry {
    pub name: &'static str,
    pub index: usize,
    pub doc: &'static [&'static str],
    pub direct_effects: &'static [Effect],
    pub possible_children: Vec<ActionSubspaceRef>,
}

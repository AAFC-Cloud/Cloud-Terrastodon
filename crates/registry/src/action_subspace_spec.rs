use crate::ActionSubspaceRef;
use crate::Effect;

/// One-layer-deep effects and possible immediate children for one action subspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSubspaceSpec {
    pub direct_effects: &'static [Effect],
    pub possible_children: Vec<ActionSubspaceRef>,
}

impl ActionSubspaceSpec {
    pub fn new(
        direct_effects: &'static [Effect],
        possible_children: impl IntoIterator<Item = ActionSubspaceRef>,
    ) -> Self {
        Self {
            direct_effects,
            possible_children: possible_children.into_iter().collect(),
        }
    }

    /// Declare a leaf subspace with direct effects and no child operations.
    pub fn leaf(direct_effects: &'static [Effect]) -> Self {
        Self {
            direct_effects,
            possible_children: Vec::new(),
        }
    }
}

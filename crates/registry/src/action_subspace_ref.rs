use crate::ActionSubspace;
use crate::SingleActionSubspace;
use crate::action_subspace_variant;
use eyre::Result;
use eyre::eyre;
use facet::Shape;

/// A typed reference to one action subspace of a possible child operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSubspaceRef {
    pub operation_shape: &'static Shape,
    pub subspace_shape: &'static Shape,
    variant: Result<(&'static str, usize), String>,
}

impl ActionSubspaceRef {
    /// Reference a specific subspace variant of the target operation shape.
    pub fn of_shape<S: ActionSubspace>(operation_shape: &'static Shape, subspace: S) -> Self {
        let variant = action_subspace_variant(subspace).map_err(|error| format!("{error:#}"));
        Self {
            operation_shape,
            subspace_shape: S::SHAPE,
            variant,
        }
    }

    /// Reference the single default subspace of a single-mode child operation.
    pub fn default_of_shape(operation_shape: &'static Shape) -> Self {
        Self::of_shape(operation_shape, SingleActionSubspace::Default)
    }

    /// Return the reflected variant name and index, surfacing invalid non-unit enums.
    pub fn resolve_variant(&self) -> Result<(&'static str, usize)> {
        self.variant
            .as_ref()
            .copied()
            .map_err(|error| eyre!("{error}"))
    }
}

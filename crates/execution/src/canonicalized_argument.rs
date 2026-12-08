use crate::PresentedArgumentSlot;
use facet_value::Value;

/// Output of one registered [`crate::ArgumentCanonicalizer`] invocation.
///
/// Pairs the canonical Facet [`Value`] for the argument subtree with any
/// presentation slots relative to that argument's own path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalizedArgument {
    pub value: Value,
    pub slots: Vec<PresentedArgumentSlot>,
}

impl CanonicalizedArgument {
    /// Create a canonicalized scalar argument carrying one presentation slot.
    #[must_use]
    pub fn scalar(value: Value, slot: PresentedArgumentSlot) -> Self {
        Self {
            value,
            slots: vec![slot],
        }
    }

    /// Create a canonicalized argument with no presentation slots.
    #[must_use]
    pub const fn value_only(value: Value) -> Self {
        Self {
            value,
            slots: Vec::new(),
        }
    }
}

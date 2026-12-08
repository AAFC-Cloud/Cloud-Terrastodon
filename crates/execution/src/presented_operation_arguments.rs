use crate::PresentedArgumentSlot;
use facet::Facet;

/// Collection of per-argument presentation slots produced while canonicalizing an operation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub struct PresentedOperationArguments {
    pub slots: Vec<PresentedArgumentSlot>,
}

impl PresentedOperationArguments {
    /// Find the presentation slot matching an exact field path.
    #[must_use]
    pub fn slot(&self, path: &[&str]) -> Option<&PresentedArgumentSlot> {
        self.slots.iter().find(|slot| {
            slot.path.len() == path.len()
                && slot
                    .path
                    .iter()
                    .zip(path)
                    .all(|(segment, expected)| segment == expected)
        })
    }
}

cloud_terrastodon_registry::register_thing!(PresentedOperationArguments);

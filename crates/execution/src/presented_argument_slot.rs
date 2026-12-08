use crate::ArgumentPresentationChoice;
use facet::Facet;

/// Per-field presentation metadata emitted during local argument canonicalization.
///
/// Each slot identifies a field path in the canonicalized argument structure,
/// its preferred display text (typically an alias when known), the underlying
/// canonical value, and all selectable presentation alternatives.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct PresentedArgumentSlot {
    pub path: Vec<String>,
    pub display: String,
    pub canonical_value: String,
    pub choices: Vec<ArgumentPresentationChoice>,
    pub unresolved_note: Option<String>,
}

impl PresentedArgumentSlot {
    /// Prepend parent path segments ahead of this slot's relative path.
    #[must_use]
    pub fn with_path_prefix(mut self, prefix: &[String]) -> Self {
        if prefix.is_empty() {
            return self;
        }
        let mut full_path = Vec::with_capacity(prefix.len() + self.path.len());
        full_path.extend(prefix.iter().cloned());
        full_path.extend(self.path);
        self.path = full_path;
        self
    }
}

cloud_terrastodon_registry::register_thing!(PresentedArgumentSlot);

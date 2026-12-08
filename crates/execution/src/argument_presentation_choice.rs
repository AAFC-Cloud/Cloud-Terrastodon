use facet::Facet;

/// One selectable presentation alternative for a canonicalized argument slot.
///
/// Approval UIs render these choices (for example, a human alias alongside its
/// canonical GUID) so reviewers can inspect or switch between alias and
/// canonical representations while saved permits still bind to the canonical
/// value.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct ArgumentPresentationChoice {
    pub label: String,
    pub value: String,
    pub is_canonical: bool,
}

cloud_terrastodon_registry::register_thing!(ArgumentPresentationChoice);

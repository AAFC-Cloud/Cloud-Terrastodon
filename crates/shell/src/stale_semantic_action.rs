use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct StaleSemanticAction {
    pub generation: u64,
    pub revision: u64,
}
cloud_terrastodon_registry::register_thing!(StaleSemanticAction);

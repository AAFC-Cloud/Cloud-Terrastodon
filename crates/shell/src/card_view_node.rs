use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct CardViewNode {
    pub title: String,
    pub body: String,
}
cloud_terrastodon_registry::register_thing!(CardViewNode);

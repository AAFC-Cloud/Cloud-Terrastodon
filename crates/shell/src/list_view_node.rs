use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ListViewNode {
    pub items: Vec<String>,
}
cloud_terrastodon_registry::register_thing!(ListViewNode);

use crate::TablePresentation;
use facet::Facet;
use std::collections::BTreeMap;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct TableViewNode {
    pub rows: Vec<BTreeMap<String, String>>,
    pub presentation: TablePresentation,
}
cloud_terrastodon_registry::register_thing!(TableViewNode);

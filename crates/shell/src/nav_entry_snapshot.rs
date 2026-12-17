use crate::NavEntrySpec;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct NavEntrySnapshot {
    pub entry: NavEntrySpec,
    pub diagnostic: Option<String>,
}
cloud_terrastodon_registry::register_thing!(NavEntrySnapshot);

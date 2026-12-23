use crate::NavEntryPresentation;
use crate::NavEntrySource;
use crate::OperationAddress;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct NavEntrySpec {
    pub key: String,
    pub source: NavEntrySource,
    pub address: Option<OperationAddress>,
    pub presentation: NavEntryPresentation,
    /// A local badge projection. Only cached catalogue selectors are accepted.
    #[facet(default)]
    pub badge_expression: Option<String>,
}
cloud_terrastodon_registry::register_thing!(NavEntrySpec);

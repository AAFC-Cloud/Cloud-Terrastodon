use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct NavEntryPresentation {
    pub label: String,
    pub icon: String,
    pub badge: Option<String>,
    pub visible: bool,
}
cloud_terrastodon_registry::register_thing!(NavEntryPresentation);

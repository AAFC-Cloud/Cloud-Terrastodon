use facet::Facet;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct CtmpItemError {
    pub code: String,
    pub message: String,
    #[facet(default)]
    pub retryable: bool,
}
cloud_terrastodon_registry::register_thing!(CtmpItemError);

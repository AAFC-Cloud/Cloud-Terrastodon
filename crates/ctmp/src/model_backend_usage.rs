use facet::Facet;

/// Token and context-window measurements reported by a CTMP model backend.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ModelBackendUsage {
    #[facet(default)]
    pub prompt_tokens: Option<u64>,
    #[facet(default)]
    pub generated_tokens: Option<u64>,
    #[facet(default)]
    pub eval_nanos: Option<u64>,
    #[facet(default)]
    pub model_maximum_context: Option<u64>,
    #[facet(default)]
    pub loaded_context: Option<u64>,
}

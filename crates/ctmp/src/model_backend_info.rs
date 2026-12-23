use facet::Facet;

/// Metadata for one model advertised by a CTMP model backend provider.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ModelBackendInfo {
    /// Provider-local model identifier passed back in [`crate::ModelBackendChatRequest::model`].
    pub id: String,
    #[facet(default)]
    pub display_name: Option<String>,
    pub provider_label: String,
    #[facet(default)]
    pub context_window_tokens: Option<u64>,
    #[facet(default)]
    pub loaded_context_tokens: Option<u64>,
    #[facet(default)]
    pub supports_tools: bool,
    #[facet(default)]
    pub supports_thinking: bool,
    #[facet(default)]
    pub supports_vision: bool,
    #[facet(default)]
    pub family: Option<String>,
    #[facet(default)]
    pub parameter_size: Option<String>,
}

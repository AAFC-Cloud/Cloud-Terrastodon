use arbitrary::Arbitrary;
use facet::Facet;

/// Template-rendering diagnostics from the [Ollama chat API](https://github.com/ollama/ollama/blob/d0e848237/api/types.go).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaChatDebugInfo {
    pub rendered_template: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub image_count: Option<u64>,
}

cloud_terrastodon_registry::register_thing!(OllamaChatDebugInfo);
cloud_terrastodon_registry::register_arbitrary!(OllamaChatDebugInfo);

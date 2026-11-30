use arbitrary::Arbitrary;
use facet::Facet;

/// Format, model family and runner details returned by [`GET /api/tags`](https://docs.ollama.com/api/tags).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaModelDetails {
    /// Present in servers which report the parent manifest.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub parent_model: Option<String>,
    pub format: String,
    pub family: String,
    /// Ollama serializes a nil family slice as null.
    pub families: Option<Vec<String>>,
    pub parameter_size: String,
    pub quantization_level: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub context_length: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub embedding_length: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub runner: Option<String>,
}

cloud_terrastodon_registry::register_thing!(OllamaModelDetails);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelDetails);

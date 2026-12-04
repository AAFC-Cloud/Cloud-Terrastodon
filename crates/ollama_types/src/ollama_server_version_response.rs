use arbitrary::Arbitrary;
use facet::Facet;

/// Version reported by a ready Ollama daemon via
/// [GET /api/version](https://docs.ollama.com/api-reference/get-version).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaServerVersionResponse {
    pub version: String,
}

cloud_terrastodon_registry::register_thing!(OllamaServerVersionResponse);
cloud_terrastodon_registry::register_arbitrary!(OllamaServerVersionResponse);

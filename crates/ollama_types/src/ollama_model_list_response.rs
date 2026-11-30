use crate::OllamaModel;
use arbitrary::Arbitrary;
use facet::Facet;

/// The installed model list returned by [`GET /api/tags`](https://docs.ollama.com/api/tags).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaModelListResponse {
    pub models: Vec<OllamaModel>,
}

cloud_terrastodon_registry::register_thing!(OllamaModelListResponse);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelListResponse);

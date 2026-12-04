use arbitrary::Arbitrary;
use facet::Facet;

/// A tensor described in [Ollama model details](https://github.com/ollama/ollama/blob/d0e848237/api/types.go#L1193-L1198).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaModelTensor {
    pub name: String,
    #[facet(rename = "type")]
    pub element_type: String,
    pub shape: Vec<u64>,
}

cloud_terrastodon_registry::register_thing!(OllamaModelTensor);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelTensor);

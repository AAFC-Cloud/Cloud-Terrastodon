use arbitrary::Arbitrary;
use facet::Facet;

/// A token probability from the [Ollama chat API](https://docs.ollama.com/api/chat#response-logprobs).
#[derive(Debug, Clone, PartialEq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaTokenLogprob {
    pub token: String,
    pub logprob: f64,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub bytes: Vec<u8>,
}

cloud_terrastodon_registry::register_thing!(OllamaTokenLogprob);
cloud_terrastodon_registry::register_arbitrary!(OllamaTokenLogprob);

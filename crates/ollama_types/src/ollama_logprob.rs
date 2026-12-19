use crate::OllamaTokenLogprob;
use arbitrary::Arbitrary;
use facet::Facet;

/// The generated token's probability and alternatives reported by [Ollama chat](https://docs.ollama.com/api/chat#response-logprobs).
#[derive(Debug, Clone, PartialEq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaLogprob {
    pub token: String,
    pub logprob: f64,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub bytes: Vec<u8>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub top_logprobs: Vec<OllamaTokenLogprob>,
}

cloud_terrastodon_registry::register_thing!(OllamaLogprob);
cloud_terrastodon_registry::register_arbitrary!(OllamaLogprob);

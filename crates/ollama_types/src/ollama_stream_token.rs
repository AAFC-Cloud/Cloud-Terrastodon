use arbitrary::Arbitrary;
use facet::Facet;

/// One incremental token emitted while streaming an [Ollama chat](https://docs.ollama.com/api/chat) turn.
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct OllamaStreamToken {
    pub sequence: u64,
    pub text: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub thinking: Option<String>,
    pub elapsed_ms: u64,
    pub done: bool,
}

cloud_terrastodon_registry::register_thing!(OllamaStreamToken);
cloud_terrastodon_registry::register_arbitrary!(OllamaStreamToken);

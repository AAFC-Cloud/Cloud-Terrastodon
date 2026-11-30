use arbitrary::Arbitrary;
use facet::Facet;

/// Author of an [Ollama chat message](https://docs.ollama.com/api/chat#body-messages-role).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "lowercase")]
#[repr(u8)]
pub enum OllamaMessageRole {
    System,
    User,
    Assistant,
    Tool,
}

cloud_terrastodon_registry::register_thing!(OllamaMessageRole);
cloud_terrastodon_registry::register_arbitrary!(OllamaMessageRole);

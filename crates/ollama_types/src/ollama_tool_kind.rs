use arbitrary::Arbitrary;
use facet::Facet;

/// A tool kind accepted by the [native chat API](https://docs.ollama.com/api/chat#body-tools).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "lowercase")]
#[repr(u8)]
pub enum OllamaToolKind {
    Function,
}

cloud_terrastodon_registry::register_thing!(OllamaToolKind);
cloud_terrastodon_registry::register_arbitrary!(OllamaToolKind);

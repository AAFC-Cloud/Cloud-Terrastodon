use crate::OllamaToolFunctionDefinition;
use crate::OllamaToolKind;
use facet::Facet;

/// A tool advertised alongside an [Ollama chat request](https://docs.ollama.com/api/chat#body-tools).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct OllamaToolDefinition {
    #[facet(rename = "type")]
    pub kind: OllamaToolKind,
    pub function: OllamaToolFunctionDefinition,
}

cloud_terrastodon_registry::register_thing!(OllamaToolDefinition);

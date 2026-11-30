use crate::OllamaToolName;
use cloud_terrastodon_azure_types::ArbitraryJson;
use facet::Facet;

/// The signature advertised in an [Ollama function tool definition](https://docs.ollama.com/capabilities/tool-calling).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct OllamaToolFunctionDefinition {
    pub name: OllamaToolName,
    pub description: String,
    /// JSON Schema for the object accepted by this function.
    pub parameters: ArbitraryJson,
}

cloud_terrastodon_registry::register_thing!(OllamaToolFunctionDefinition);

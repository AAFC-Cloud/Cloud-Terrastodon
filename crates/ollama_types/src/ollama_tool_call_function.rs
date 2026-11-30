use crate::OllamaToolName;
use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::ArbitraryJson;
use facet::Facet;
use indexmap::IndexMap;

/// The function and arguments within an [Ollama tool call](https://docs.ollama.com/capabilities/tool-calling).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaToolCallFunction {
    /// Ollama parsers can repeat zero across calls in the same response.
    #[facet(default)]
    pub index: usize,
    pub name: OllamaToolName,
    /// The signature of the admitted tool determines the keys and value types.
    /// Preserve their order when sending the calling assistant message back.
    pub arguments: IndexMap<String, ArbitraryJson>,
}

cloud_terrastodon_registry::register_thing!(OllamaToolCallFunction);
cloud_terrastodon_registry::register_arbitrary!(OllamaToolCallFunction);

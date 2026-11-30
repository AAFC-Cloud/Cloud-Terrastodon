use crate::OllamaToolCallFunction;
use crate::OllamaToolKind;
use arbitrary::Arbitrary;
use facet::Facet;

/// A model's [request to invoke a tool](https://docs.ollama.com/capabilities/tool-calling).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaToolCall {
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub id: Option<String>,
    /// Included by some servers and examples. Native Go responses omit it.
    #[facet(rename = "type", default, skip_serializing_if = Option::is_none)]
    pub kind: Option<OllamaToolKind>,
    pub function: OllamaToolCallFunction,
}

cloud_terrastodon_registry::register_thing!(OllamaToolCall);
cloud_terrastodon_registry::register_arbitrary!(OllamaToolCall);

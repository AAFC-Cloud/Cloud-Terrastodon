use crate::OllamaImage;
use crate::OllamaMessageRole;
use crate::OllamaToolCall;
use arbitrary::Arbitrary;
use facet::Facet;

/// A message in an [Ollama conversation](https://docs.ollama.com/api/chat#body-messages).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaMessage {
    pub role: OllamaMessageRole,
    /// Tool-call and thinking-only chunks can have empty content.
    #[facet(default)]
    pub content: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub thinking: Option<String>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub images: Vec<OllamaImage>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub tool_calls: Vec<OllamaToolCall>,
    /// Preserve the requested name when replying to a tool call, including a rejection.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub tool_name: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub tool_call_id: Option<String>,
}

impl OllamaMessage {
    /// Construct a message containing text only.
    pub fn new(role: OllamaMessageRole, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            thinking: None,
            images: Vec::new(),
            tool_calls: Vec::new(),
            tool_name: None,
            tool_call_id: None,
        }
    }
}

cloud_terrastodon_registry::register_thing!(OllamaMessage);
cloud_terrastodon_registry::register_arbitrary!(OllamaMessage);

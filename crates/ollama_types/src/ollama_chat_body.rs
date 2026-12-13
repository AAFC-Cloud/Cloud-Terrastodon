use crate::OllamaChatOptions;
use crate::OllamaMessage;
use crate::OllamaModelName;
use crate::OllamaToolDefinition;
use facet::Facet;

/// Request body for [`POST /api/chat`](https://docs.ollama.com/api/chat).
#[derive(Debug, Clone, Facet)]
pub struct OllamaChatBody {
    pub model: OllamaModelName,
    pub messages: Vec<OllamaMessage>,
    pub stream: bool,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub tools: Vec<OllamaToolDefinition>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub options: Option<OllamaChatOptions>,
}

cloud_terrastodon_registry::register_thing!(OllamaChatBody);

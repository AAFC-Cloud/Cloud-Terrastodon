use super::ChatMeasurement;
use cloud_terrastodon_ollama_types::OllamaMessage;

/// Completed assistant turn returned by any [`super::ChatModelBackend`].
#[derive(Debug, Clone)]
pub struct ChatModelTurnResponse {
    pub message: OllamaMessage,
    pub done_reason: Option<String>,
    pub measurement: ChatMeasurement,
}

use super::ChatMessageId;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaMessage;
use facet::Facet;
use jiff::Timestamp;

/// The actual author is independent of the role supplied to the model.
#[derive(Clone, Debug, Facet)]
pub struct ChatMessage {
    pub id: ChatMessageId,
    pub created_at: Timestamp,
    pub author: ExecutionOrigin,
    pub message: OllamaMessage,
}
impl ChatMessage {
    pub fn new(author: ExecutionOrigin, message: OllamaMessage) -> Self {
        Self {
            id: ChatMessageId::default(),
            created_at: Timestamp::now(),
            author,
            message,
        }
    }
}

use super::ChatState;
use crate::AgentChatThreadId;
use cloud_terrastodon_ollama_types::OllamaModelName;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub struct ChatStatus {
    pub chat_id: AgentChatThreadId,
    pub created_at: jiff::Timestamp,
    pub title: String,
    pub model: OllamaModelName,
    pub revision: u64,
    pub state: ChatState,
    pub paused: bool,
    pub pending: usize,
}

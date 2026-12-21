use super::ChatState;
use crate::AgentChatThreadId;
use crate::CommandProfileId;
use cloud_terrastodon_ollama_types::OllamaModelName;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub struct ChatStatus {
    pub chat_id: AgentChatThreadId,
    pub created_at: jiff::Timestamp,
    /// Time of the most recent event at this revision.
    pub updated_at: jiff::Timestamp,
    pub title: String,
    pub model: OllamaModelName,
    /// Governs tool execution and sharing. The default follows the workspace.
    #[facet(default)]
    pub profile: CommandProfileId,
    pub revision: u64,
    pub state: ChatState,
    pub paused: bool,
    pub pending: usize,
}

use super::{ChatMessageId, QueuedMessage};
use cloud_terrastodon_ollama_types::OllamaModelName;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum ChatChange {
    Created {
        model: OllamaModelName,
        title: String,
        system_prompt: String,
    },
    Enqueued(QueuedMessage),
    Renamed(crate::AgentChatThreadTitle),
    Model(OllamaModelName),
    Permissions {
        profile: crate::CommandProfileId,
        reads_until: Option<jiff::Timestamp>,
    },
    Delivered(ChatMessageId),
    Edit(super::ChatEdit),
    Commit {
        draft: super::ChatContextDraftId,
        revision: u32,
    },
    Driver(Option<crate::NotebookId>),
    Progress(super::ChatProgress),
    Limits(super::ChatLimits),
    ReplaceContext(Vec<super::ChatMessage>),
    Paused,
    Resumed,
}

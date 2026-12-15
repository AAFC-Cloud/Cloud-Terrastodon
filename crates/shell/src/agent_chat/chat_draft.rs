use crate::agent_chat::ChatMessage;
use crate::agent_chat::ChatMessageId;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaMessage;
use facet::Facet;
use jiff::Timestamp;

/// A composed message that is not yet eligible for delivery.
///
/// The message ID is the draft identity. Revisions make concurrent edits
/// compare-and-swap against the revision the editor read.
#[derive(Clone, Debug, Facet)]
pub struct ChatDraft {
    pub revision: u32,
    pub updated_at: Timestamp,
    pub message: ChatMessage,
}

impl ChatDraft {
    pub fn new(author: ExecutionOrigin, message: OllamaMessage) -> Self {
        Self::from_message(ChatMessage::new(author, message))
    }

    pub fn from_message(message: ChatMessage) -> Self {
        Self {
            revision: 1,
            updated_at: message.created_at,
            message,
        }
    }

    pub fn id(&self) -> ChatMessageId {
        self.message.id
    }

    /// Produce the next revision without discarding the draft's identity or author.
    pub fn revised(&self, message: OllamaMessage) -> Self {
        Self {
            revision: self.revision + 1,
            updated_at: Timestamp::now(),
            message: ChatMessage {
                message,
                ..self.message.clone()
            },
        }
    }
}

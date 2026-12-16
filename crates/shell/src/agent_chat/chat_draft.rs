use crate::agent_chat::ChatMessage;
use crate::agent_chat::ChatMessageId;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_ollama_types::OllamaMessage;
use facet::Facet;
use jiff::Timestamp;

/// A composed message that is not yet eligible for delivery.
///
/// The message ID is the draft identity. Revisions make concurrent edits
/// compare-and-swap against the revision the editor read.
#[derive(Clone, Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ChatDraft {
    #[facet(default)]
    pub created_by: Option<CallerPrincipal>,
    #[facet(default)]
    pub last_edited_by: Option<CallerPrincipal>,
    pub revision: u32,
    pub updated_at: Timestamp,
    pub message: ChatMessage,
}

impl ChatDraft {
    pub fn new(caller: CallerPrincipal, message: OllamaMessage) -> Self {
        Self {
            created_by: Some(caller.clone()),
            last_edited_by: Some(caller.clone()),
            ..Self::from_message(ChatMessage::new(caller.origin(), message))
        }
    }

    pub fn from_message(message: ChatMessage) -> Self {
        Self {
            created_by: None,
            last_edited_by: None,
            revision: 1,
            updated_at: message.created_at,
            message,
        }
    }

    pub fn id(&self) -> ChatMessageId {
        self.message.id
    }

    /// Produce the next revision without discarding the draft's identity or author.
    pub fn revised(&self, editor: CallerPrincipal, message: OllamaMessage) -> Self {
        Self {
            created_by: self.created_by.clone(),
            last_edited_by: Some(editor),
            revision: self.revision + 1,
            updated_at: Timestamp::now(),
            message: ChatMessage {
                message,
                ..self.message.clone()
            },
        }
    }
}

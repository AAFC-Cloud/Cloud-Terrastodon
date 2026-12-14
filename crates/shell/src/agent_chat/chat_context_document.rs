use crate::agent_chat::ChatMessage;
use facet::Facet;

/// Structured transfer form for a detached context draft.
///
/// Importing creates a draft with its own identity. The optional source revision
/// is metadata from the exporting chat, not a promise that the revision still exists.
#[derive(Clone, Debug, Facet)]
pub struct ChatContextDocument {
    pub source_revision: Option<u64>,
    pub messages: Vec<ChatMessage>,
}

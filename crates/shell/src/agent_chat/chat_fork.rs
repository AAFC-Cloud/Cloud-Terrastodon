use crate::AgentChatThreadId;
use facet::Facet;
use jiff::Timestamp;

/// Backlink from a forked chat to the exact parent revision it started from.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct ChatFork {
    pub parent_chat_id: AgentChatThreadId,
    pub source_revision: u64,
    pub created_at: Timestamp,
}

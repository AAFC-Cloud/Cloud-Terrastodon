use crate::agent_chat::ChatMessage;
use facet::Facet;

/// One message position whose identity was kept but whose contents changed.
#[derive(Clone, Debug, Facet)]
pub struct ChatContextReplacement {
    pub current: ChatMessage,
    pub draft: ChatMessage,
}

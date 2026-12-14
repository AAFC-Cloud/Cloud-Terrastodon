use super::{ChatDelivery, ChatMessage};
use facet::Facet;
#[derive(Clone, Debug, Facet)]
pub struct QueuedMessage {
    pub delivery: ChatDelivery,
    pub message: ChatMessage,
}

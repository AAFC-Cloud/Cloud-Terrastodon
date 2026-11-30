use super::agent_chat_review::AgentChatReview;
use super::agent_chat_turn_event::AgentChatTurnEvent;
use teamy_cancellation::CancellationToken;
use tokio::sync::mpsc::UnboundedReceiver;

/// Turn-local reply stream and pending permission decision.
pub(super) struct AgentChatTurn {
    pub events: UnboundedReceiver<AgentChatTurnEvent>,
    pub cancellation: CancellationToken,
    pub review: Option<AgentChatReview>,
}

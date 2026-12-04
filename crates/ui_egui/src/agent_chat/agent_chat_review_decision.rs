use super::agent_chat_reply_stopped::AgentChatReplyStopped;
use eyre::Result;

/// Authorization for a reviewed operation and whether the turn should continue.
pub(super) enum AgentChatReviewDecision<T = ()> {
    Approve(T),
    DenyAndContinue,
    DenyAndStop,
}

impl<T> AgentChatReviewDecision<T> {
    pub(super) fn into_permission(self) -> Result<Option<T>> {
        match self {
            Self::Approve(value) => Ok(Some(value)),
            Self::DenyAndContinue => Ok(None),
            Self::DenyAndStop => Err(AgentChatReplyStopped.into()),
        }
    }
}

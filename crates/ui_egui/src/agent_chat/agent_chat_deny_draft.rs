use super::agent_chat_deny_follow_up::AgentChatDenyFollowUp;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use facet::Facet;

/// Drafted denial fields submitted when rejecting an Agent Chat approval request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub(super) struct AgentChatDenyDraft {
    /// Whether to return the denial to the model or stop the reply.
    pub after_denying: AgentChatDenyFollowUp,
    /// Optional deny reason…
    pub reason: String,
}

impl AgentChatDenyDraft {
    pub(super) fn into_decision<T>(self) -> AgentChatReviewDecision<T> {
        match self.after_denying {
            AgentChatDenyFollowUp::ContinueTurn => {
                AgentChatReviewDecision::deny_and_continue(Some(self.reason))
            }
            AgentChatDenyFollowUp::StopReply => {
                AgentChatReviewDecision::deny_and_stop(Some(self.reason))
            }
        }
    }
}

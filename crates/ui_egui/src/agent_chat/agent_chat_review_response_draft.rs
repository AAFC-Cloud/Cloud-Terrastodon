use super::agent_chat_deny_draft::AgentChatDenyDraft;
use super::agent_chat_deny_follow_up::AgentChatDenyFollowUp;
use facet::Facet;

/// Top-level drafted user response for a blocking Agent Chat review prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatReviewResponseDraft {
    /// Approve this review request.
    #[default]
    Approve,
    /// Deny this review request.
    Deny(AgentChatDenyDraft),
}

impl AgentChatReviewResponseDraft {
    pub(super) const VARIANT_APPROVE: usize = 0;

    pub(super) const fn is_deny_and_stop(&self) -> bool {
        matches!(
            self,
            Self::Deny(AgentChatDenyDraft {
                after_denying: AgentChatDenyFollowUp::StopReply,
                ..
            })
        )
    }
}

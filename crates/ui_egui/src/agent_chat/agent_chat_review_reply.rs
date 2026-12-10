use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_review_decision::AgentChatReviewDecision;

/// Reply sent from a blocking [`super::agent_chat_review::AgentChatReview`] prompt.
pub(super) struct AgentChatReviewReply {
    pub decision: AgentChatReviewDecision,
    /// Optional post-run permit or rule promotions keyed by stage invocation text.
    pub promoted_permissions: Vec<(String, AgentChatPipelinePermission)>,
}

impl AgentChatReviewReply {
    pub(super) fn decision_only(decision: AgentChatReviewDecision) -> Self {
        Self {
            decision,
            promoted_permissions: Vec::new(),
        }
    }
}

impl From<AgentChatReviewDecision> for AgentChatReviewReply {
    fn from(decision: AgentChatReviewDecision) -> Self {
        Self::decision_only(decision)
    }
}

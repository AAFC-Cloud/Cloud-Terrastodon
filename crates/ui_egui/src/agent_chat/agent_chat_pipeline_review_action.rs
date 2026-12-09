use super::agent_chat_pipeline_approval::AgentChatPipelineApproval;
use super::agent_chat_review_decision::AgentChatReviewDecision;

/// Requests from an inline pipeline review to the waiting chat turn.
pub(super) enum AgentChatPipelineReviewAction {
    Retry,
    Decide(AgentChatReviewDecision<AgentChatPipelineApproval>),
}

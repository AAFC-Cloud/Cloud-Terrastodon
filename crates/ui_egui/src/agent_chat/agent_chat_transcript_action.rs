use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;

/// An interaction emitted from a transcript entry back to the Agent Chat screen.
pub(super) enum AgentChatTranscriptAction {
    Refine(AgentChatRuleRefinement),
    Promote {
        stage_index: usize,
        permission: AgentChatPipelinePermission,
    },
}

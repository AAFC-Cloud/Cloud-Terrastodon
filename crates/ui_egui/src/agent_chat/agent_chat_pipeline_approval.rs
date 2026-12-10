use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;

/// The user's approval payload for a reviewed shell pipeline.
pub(super) struct AgentChatPipelineApproval {
    pub permissions: Vec<(usize, AgentChatPipelinePermission)>,
    /// Stage indexes approved once whose permit-more-than-once decision was deferred until results arrive.
    pub deferred_stages: Vec<usize>,
    /// Optional per-call output-sharing choice selected during command approval.
    /// `None` preserves the configured `ToolResult` policy (including hard `Deny`).
    pub output_sharing: Option<AgentChatOutputSharingChoice>,
}

impl AgentChatPipelineApproval {
    #[cfg(test)]
    pub(super) fn permissions_only(permissions: Vec<(usize, AgentChatPipelinePermission)>) -> Self {
        Self {
            permissions,
            deferred_stages: Vec::new(),
            output_sharing: None,
        }
    }
}

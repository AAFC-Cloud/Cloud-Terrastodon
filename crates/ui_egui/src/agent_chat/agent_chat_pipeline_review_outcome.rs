use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use cloud_terrastodon_shell::AgentShellStage;

/// Outcome returned after reviewing a shell pipeline before execution.
pub(super) struct AgentChatPipelineReviewOutcome {
    pub output_sharing: Option<AgentChatOutputSharingChoice>,
    /// Stages approved once with the user requesting a permit-promotion review after seeing results.
    pub deferred_stages: Vec<AgentShellStage>,
}

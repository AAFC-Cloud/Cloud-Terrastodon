use cloud_terrastodon_shell::AgentCommandRule;

/// An approval that also changes how future commands in a pipeline are reviewed.
#[derive(Clone)]
pub(super) enum AgentChatPipelinePermission {
    SaveRule(AgentCommandRule),
    GrantReadScope,
}

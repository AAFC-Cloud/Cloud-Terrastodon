use facet::Facet;
/// Inspect the context and output token limits.
#[derive(Debug, Facet)]
pub struct AgentChatLimitsShowArgs {
    /// Estimate a detached context instead of the current one.
    #[facet(figue::named, default)]
    pub draft: Option<super::ChatContextDraftId>,
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatLimitsShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatLimitsShowArgs, ask_by_default: true, effects = [Read]);

use facet::Facet;
/// Suspend new work without cancelling active work.
#[derive(Debug, Facet)]
pub struct AgentChatPauseArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatPauseArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatPauseArgs, ask_by_default: true, effects = [Write]);

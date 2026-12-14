use facet::Facet;
/// Release a notebook assignment for manual or GUI execution.
#[derive(Debug, Facet)]
pub struct AgentChatDriverResetArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatDriverResetArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatDriverResetArgs, ask_by_default: true, effects = [Write]);

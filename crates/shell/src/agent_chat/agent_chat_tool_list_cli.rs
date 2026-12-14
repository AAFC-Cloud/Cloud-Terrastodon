use facet::Facet;
/// List the advertised functions for this chat.
#[derive(Debug, Facet)]
pub struct AgentChatToolListArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatToolListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatToolListArgs, ask_by_default: true, effects = [Read]);

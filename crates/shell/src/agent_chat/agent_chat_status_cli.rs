use facet::Facet;
/// Show the current chat state without advancing it.
#[derive(Debug, Facet)]
pub struct AgentChatStatusArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatStatusArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatStatusArgs, ask_by_default: true, effects = [Read]);

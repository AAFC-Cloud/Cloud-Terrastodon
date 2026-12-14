use facet::Facet;
/// Cancel the active turn.
#[derive(Debug, Facet)]
pub struct AgentChatCancelArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatCancelArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatCancelArgs, ask_by_default: true, effects = [Write]);

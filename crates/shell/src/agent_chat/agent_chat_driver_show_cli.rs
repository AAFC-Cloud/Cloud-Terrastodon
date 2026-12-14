use facet::Facet;
/// Show the notebook assigned to advance this chat.
#[derive(Debug, Facet)]
pub struct AgentChatDriverShowArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatDriverShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatDriverShowArgs, ask_by_default: true, effects = [Read]);

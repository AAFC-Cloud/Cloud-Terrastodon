use facet::Facet;
/// Skip all outstanding proposals and request another inference.
#[derive(Debug, Facet)]
pub struct AgentChatSupersedeArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatSupersedeArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatSupersedeArgs, ask_by_default: true, effects = [Write]);

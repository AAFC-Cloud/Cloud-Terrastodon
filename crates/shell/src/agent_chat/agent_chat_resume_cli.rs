use facet::Facet;
/// Allow work on a paused chat.
#[derive(Debug, Facet)]
pub struct AgentChatResumeArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatResumeArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatResumeArgs, ask_by_default: true, effects = [Write]);

use facet::Facet;
/// Block until one transition finishes or input is required.
#[derive(Debug, Facet)]
pub struct AgentChatStepArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatStepArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatStepArgs, ask_by_default: true, effects = [Write]);

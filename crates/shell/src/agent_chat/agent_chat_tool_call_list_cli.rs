use facet::Facet;
/// List proposals, stage reviews, outcomes and exact replies.
#[derive(Debug, Facet)]
pub struct AgentChatToolCallListArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatToolCallListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatToolCallListArgs, ask_by_default: true, effects = [Read]);

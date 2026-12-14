use facet::Facet;
/// List delivered and pending messages, optionally after an absolute timestamp.
#[derive(Debug, Facet)]
pub struct AgentChatMessageListArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Only messages created strictly after this instant.
    #[facet(figue::named, default)]
    pub after: Option<jiff::Timestamp>,
}
cloud_terrastodon_registry::register_thing!(AgentChatMessageListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatMessageListArgs, ask_by_default: true, effects = [Read]);

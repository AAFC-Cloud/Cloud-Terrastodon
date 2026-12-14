use facet::Facet;
/// Read ordered chat changes since a revision.
#[derive(Debug, Facet)]
pub struct AgentChatEventListArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Exclude this revision and all earlier events.
    #[facet(figue::named, default)]
    pub after: u64,
}
cloud_terrastodon_registry::register_thing!(AgentChatEventListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatEventListArgs, ask_by_default: true, effects = [Read]);

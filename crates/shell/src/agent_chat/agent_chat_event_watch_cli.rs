use facet::Facet;
/// Wait for changes and return all new events.
#[derive(Debug, Facet)]
pub struct AgentChatEventWatchArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Exclude this revision and all earlier events.
    #[facet(figue::named, default)]
    pub after: u64,
}
cloud_terrastodon_registry::register_thing!(AgentChatEventWatchArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatEventWatchArgs,
    ask_by_default: true,
    effects = [Read],
    streams_rows = true,
    page_eligible = false,
);

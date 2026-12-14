use facet::Facet;
/// Inspect the current chat or replay a particular revision.
#[derive(Debug, Facet)]
pub struct AgentChatShowArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Last revision to replay.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}
cloud_terrastodon_registry::register_thing!(AgentChatShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatShowArgs, ask_by_default: true, effects = [Read]);

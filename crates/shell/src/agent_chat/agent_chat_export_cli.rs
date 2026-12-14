use facet::Facet;
/// Return the versioned audit history including model requests.
#[derive(Debug, Facet)]
pub struct AgentChatExportArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
cloud_terrastodon_registry::register_thing!(AgentChatExportArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatExportArgs, ask_by_default: true, effects = [Read]);

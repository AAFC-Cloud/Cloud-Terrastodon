use facet::Facet;
/// Set the chat command profile. Omit --permit-reads to revoke temporary reads.
#[derive(Debug, Facet)]
pub struct AgentChatPermissionsArgs {
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Built-in command profile ID, for example built-in:manual.
    #[facet(figue::named)]
    pub profile: String,
    /// Permit read-only action trees for fifteen minutes under Command defaults.
    #[facet(figue::named, default)]
    pub permit_reads: bool,
}
cloud_terrastodon_registry::register_thing!(AgentChatPermissionsArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatPermissionsArgs, ask_by_default: true, effects = [Write]);

use facet::Facet;
/// Pump the chat to idle, yielding on approval by default.
#[derive(Debug, Facet)]
pub struct AgentChatWaitArgs {
    /// Remain available for subsequent queued messages, keeping the shell session alive.
    #[facet(figue::named, default)]
    pub follow: bool,
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Return when a decision is needed.
    #[facet(figue::named, default = true, rename = "yield")]
    pub yield_on_approval: bool,
}
cloud_terrastodon_registry::register_thing!(AgentChatWaitArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatWaitArgs, ask_by_default: true, effects = [Write]);

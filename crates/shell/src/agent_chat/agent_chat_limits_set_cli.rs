use facet::Facet;
/// Set context or output sharing token limits.
#[derive(Debug, Facet)]
pub struct AgentChatLimitsSetArgs {
    /// Restore model context inheritance.
    #[facet(figue::named, default)]
    pub inherit: bool,
    /// Request the model maximum measured on the last inference.
    #[facet(figue::named, default)]
    pub max: bool,
    /// Restore the default output sharing allowance.
    #[facet(figue::named, default)]
    pub inherit_share: bool,
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Requested model context.
    #[facet(figue::named, default)]
    pub context_tokens: Option<u64>,
    /// Maximum estimated result tokens.
    #[facet(figue::named, default)]
    pub share_tokens: Option<u64>,
}
cloud_terrastodon_registry::register_thing!(AgentChatLimitsSetArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatLimitsSetArgs, ask_by_default: true, effects = [Write]);

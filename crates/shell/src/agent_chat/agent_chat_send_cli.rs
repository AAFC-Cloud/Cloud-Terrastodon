use facet::Facet;
/// Persist a message for the next turn or steer the active turn.
#[derive(Debug, Facet)]
pub struct AgentChatSendArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Message text.
    #[facet(figue::positional)]
    pub text: String,
    /// Message role in the model context. Authorship is recorded independently.
    #[facet(figue::named, default)]
    pub role: Option<cloud_terrastodon_ollama_types::OllamaMessageRole>,
    /// Deliver before the next inference when busy.
    #[facet(figue::named, default)]
    pub steer: bool,
    /// Explicitly queue for the next turn.
    #[facet(figue::named, default)]
    pub queue: bool,
}
cloud_terrastodon_registry::register_thing!(AgentChatSendArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatSendArgs, ask_by_default: true, effects = [Write]);

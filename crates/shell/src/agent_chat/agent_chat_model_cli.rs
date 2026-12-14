use facet::Facet;
/// Select a model for future turns.
#[derive(Debug, Facet)]
pub struct AgentChatModelArgs {
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    #[facet(figue::positional)]
    pub model: cloud_terrastodon_ollama_types::OllamaModelName,
}
cloud_terrastodon_registry::register_thing!(AgentChatModelArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatModelArgs, ask_by_default: true, effects = [Write]);

use facet::Facet;
/// Create an idle chat in the current profile.
#[derive(Debug, Facet)]
pub struct AgentChatCreateArgs {
    /// Installed Ollama model name.
    #[facet(figue::named)]
    pub model: cloud_terrastodon_ollama_types::OllamaModelName,
    /// Title for the chat list.
    #[facet(figue::named, default)]
    pub title: Option<crate::AgentChatThreadTitle>,
}
cloud_terrastodon_registry::register_thing!(AgentChatCreateArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatCreateArgs, ask_by_default: true, effects = [Write]);

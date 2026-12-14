use facet::Facet;
/// Give a notebook exclusive responsibility for advancing this chat.
#[derive(Debug, Facet)]
pub struct AgentChatDriverSetArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Notebook ID.
    #[facet(figue::positional)]
    pub notebook: crate::NotebookId,
}
cloud_terrastodon_registry::register_thing!(AgentChatDriverSetArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatDriverSetArgs, ask_by_default: true, effects = [Write]);

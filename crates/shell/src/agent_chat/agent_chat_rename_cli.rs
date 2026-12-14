use facet::Facet;
/// Rename a chat.
#[derive(Debug, Facet)]
pub struct AgentChatRenameArgs {
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    #[facet(figue::positional)]
    pub title: crate::AgentChatThreadTitle,
}
cloud_terrastodon_registry::register_thing!(AgentChatRenameArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatRenameArgs, ask_by_default: true, effects = [Write]);

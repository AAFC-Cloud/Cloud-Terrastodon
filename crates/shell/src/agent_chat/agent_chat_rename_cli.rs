use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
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
cloud_terrastodon_registry::register_agent_command!(AgentChatRenameArgs, ask_by_default: false, effects = [Write]);
crate::register_shell_command_context!(
    AgentChatRenameArgs,
    ShellCommandContextRequirement::new::<AgentChatRenameArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::AgentChatThread,
        ])
        .with_renames_chat_thread(true),
);

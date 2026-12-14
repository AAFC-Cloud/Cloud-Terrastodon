use crate::AgentChatThreadId;
use crate::AgentChatThreadTitle;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Rename an open Agent Chat thread by its ID.
#[derive(Debug, Facet)]
pub struct AgentThreadRenameArgs {
    /// The thread ID shown in the Agent Chat interface.
    #[facet(figue::positional)]
    pub thread_id: AgentChatThreadId,
    /// The new title. Quote titles containing spaces.
    #[facet(figue::positional)]
    pub title: AgentChatThreadTitle,
}

impl AgentThreadRenameArgs {
    pub(crate) fn invoke(
        self,
        rules: &crate::AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        rules.chats().append(
            self.thread_id,
            None,
            origin,
            crate::agent_chat::ChatChange::Renamed(self.title.clone()),
        )?;
        Ok(CliOutput::facet(self.title))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        AgentChatThreadTitle::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentThreadRenameArgs);
cloud_terrastodon_registry::register_agent_command!(AgentThreadRenameArgs, ask_by_default: false, effects = [Write]);
crate::register_shell_command_context!(
    AgentThreadRenameArgs,
    ShellCommandContextRequirement::new::<AgentThreadRenameArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::AgentChatThread,
        ])
        .with_renames_chat_thread(true),
);

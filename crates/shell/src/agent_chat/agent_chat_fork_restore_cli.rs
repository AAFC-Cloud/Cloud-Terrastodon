use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Publish an earlier context as a new revision of the same chat.
#[derive(Debug, Facet)]
pub struct AgentChatForkRestoreArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Revision whose context should be restored.
    #[facet(figue::positional)]
    pub revision: u64,
}

impl AgentChatForkRestoreArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let current = store.snapshot(self.chat_id)?;
        ensure!(
            self.revision <= current.status.revision,
            "Unknown revision {}",
            self.revision
        );
        let target = store.at(self.chat_id, Some(self.revision))?;
        let updated = store.append(
            self.chat_id,
            Some(current.status.revision),
            origin,
            ChatChange::ReplaceContext(target.messages),
        )?;
        Ok(CliOutput::facet(updated.status))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatForkRestoreArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatForkRestoreArgs,
    ask_by_default: true,
    effects = [Write],
);

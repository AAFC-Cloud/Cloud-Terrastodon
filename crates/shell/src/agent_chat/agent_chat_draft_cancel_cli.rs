use super::ChatEdit;
use super::ChatMessageId;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use crate::agent_chat::ChatStatus;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Prevent a queued message from being delivered.
#[derive(Debug, Facet)]
pub struct AgentChatDraftCancelArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Queued message ID.
    #[facet(figue::positional)]
    pub message_id: ChatMessageId,
}

impl AgentChatDraftCancelArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let updated = rules.chats().append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::QueueCancelled {
                message_id: self.message_id,
            }),
        )?;
        let status: ChatStatus = updated.status;
        Ok(CliOutput::facet(status))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftCancelArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftCancelArgs,
    ask_by_default: true,
    effects = [Write],
);

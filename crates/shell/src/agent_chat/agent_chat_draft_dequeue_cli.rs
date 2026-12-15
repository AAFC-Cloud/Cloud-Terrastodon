use super::ChatDraft;
use super::ChatEdit;
use super::ChatMessageId;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Move a queued message back into drafts so later messages can proceed.
#[derive(Debug, Facet)]
pub struct AgentChatDraftDequeueArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Queued message ID.
    #[facet(figue::positional)]
    pub message_id: ChatMessageId,
}

impl AgentChatDraftDequeueArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let updated = rules.chats().append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::QueueDequeued {
                message_id: self.message_id,
            }),
        )?;
        let draft: ChatDraft = updated
            .draft(self.message_id)
            .ok_or_else(|| eyre::eyre!("Dequeued message {} is not a draft", self.message_id))?
            .clone();
        Ok(CliOutput::facet(draft))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftDequeueArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftDequeueArgs,
    ask_by_default: true,
    effects = [Write],
);

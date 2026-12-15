use super::ChatEdit;
use super::ChatMessageId;
use super::chat_edit_cli_support::draft;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use crate::agent_chat::ChatDelivery;
use crate::agent_chat::ChatStatus;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Make a draft eligible for delivery at an explicit queue position.
#[derive(Debug, Facet)]
pub struct AgentChatDraftQueueArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Draft message ID.
    #[facet(figue::positional)]
    pub draft_id: ChatMessageId,
    /// 0-based queue position. Defaults to the end of the queue.
    #[facet(figue::named, default)]
    pub position: Option<usize>,
    /// Deliver before the next inference when the chat is busy.
    #[facet(figue::named, default)]
    pub steer: bool,
}

impl AgentChatDraftQueueArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let snapshot = store.snapshot(self.chat_id)?;
        draft(&snapshot, self.draft_id)?;
        let updated = store.append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::QueueEnqueued {
                message_id: self.draft_id,
                delivery: if self.steer {
                    ChatDelivery::Steer
                } else {
                    ChatDelivery::Queue
                },
                position: self.position,
            }),
        )?;
        let status: ChatStatus = updated.status;
        Ok(CliOutput::facet(status))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftQueueArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftQueueArgs,
    ask_by_default: true,
    effects = [Write],
);

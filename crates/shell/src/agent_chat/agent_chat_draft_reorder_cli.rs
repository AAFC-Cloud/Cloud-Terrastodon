use super::ChatEdit;
use super::ChatMessageId;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use crate::agent_chat::QueuedMessage;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Set the exact delivery order of queued messages.
#[derive(Debug, Facet)]
pub struct AgentChatDraftReorderArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Complete queue order as message IDs.
    #[facet(figue::positional)]
    pub order: Vec<ChatMessageId>,
}

impl AgentChatDraftReorderArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let updated = rules.chats().append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::QueueReordered { order: self.order }),
        )?;
        let queue: Vec<QueuedMessage> = updated.queue;
        Ok(CliOutput::facet(queue))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftReorderArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftReorderArgs,
    ask_by_default: true,
    effects = [Write],
);

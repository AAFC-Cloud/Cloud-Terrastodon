use super::ChatDraft;
use super::ChatEdit;
use super::ChatMessageId;
use super::chat_edit_cli_support::draft;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Discard a draft.
#[derive(Debug, Facet)]
pub struct AgentChatDraftRemoveArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Draft message ID.
    #[facet(figue::positional)]
    pub draft_id: ChatMessageId,
}

impl AgentChatDraftRemoveArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let snapshot = store.snapshot(self.chat_id)?;
        let draft: ChatDraft = draft(&snapshot, self.draft_id)?.clone();
        store.append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::DraftRemoved(draft.id())),
        )?;
        Ok(CliOutput::facet(draft))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftRemoveArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftRemoveArgs,
    ask_by_default: true,
    effects = [Write],
);

use super::ChatContextDraft;
use super::ChatContextDraftId;
use super::ChatEdit;
use super::chat_edit_cli_support::context_draft;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Discard a context draft.
#[derive(Debug, Facet)]
pub struct AgentChatContextRemoveArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Context draft ID.
    #[facet(figue::positional)]
    pub draft_id: ChatContextDraftId,
}

impl AgentChatContextRemoveArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let snapshot = store.snapshot(self.chat_id)?;
        let draft: ChatContextDraft = context_draft(&snapshot, self.draft_id)?.clone();
        store.append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::ContextDraftRemoved(draft.id)),
        )?;
        Ok(CliOutput::facet(draft))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextRemoveArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextRemoveArgs,
    ask_by_default: true,
    effects = [Write],
);

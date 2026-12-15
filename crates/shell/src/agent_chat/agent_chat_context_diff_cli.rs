use super::ChatContextDiff;
use super::ChatContextDraftId;
use super::chat_edit_cli_support::context_draft;
use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Compare a draft with the active context.
#[derive(Debug, Facet)]
pub struct AgentChatContextDiffArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Context draft ID.
    #[facet(figue::positional)]
    pub draft_id: ChatContextDraftId,
}

impl AgentChatContextDiffArgs {
    pub(crate) fn invoke(self, rules: &AgentApprovalStore) -> Result<CliOutput> {
        let store = rules.chats();
        let snapshot = store.snapshot(self.chat_id)?;
        let draft = context_draft(&snapshot, self.draft_id)?;
        let diff: ChatContextDiff = ChatContextDiff::between(draft, &snapshot);
        Ok(CliOutput::facet(diff))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextDiffArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextDiffArgs,
    ask_by_default: true,
    effects = [Read],
);

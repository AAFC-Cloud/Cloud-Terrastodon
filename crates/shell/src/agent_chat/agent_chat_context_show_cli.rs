use super::ChatContextDraft;
use super::ChatContextDraftId;
use super::chat_edit_cli_support::context_draft;
use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Show one detached context draft.
#[derive(Debug, Facet)]
pub struct AgentChatContextShowArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Context draft ID.
    #[facet(figue::positional)]
    pub draft_id: ChatContextDraftId,
}

impl AgentChatContextShowArgs {
    pub(crate) fn invoke(self, rules: &AgentApprovalStore) -> Result<CliOutput> {
        let snapshot = rules.chats().snapshot(self.chat_id)?;
        let draft: ChatContextDraft = context_draft(&snapshot, self.draft_id)?.clone();
        Ok(CliOutput::facet(draft))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextShowArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextShowArgs,
    ask_by_default: true,
    effects = [Read],
);

use super::ChatContextDocument;
use super::ChatContextDraftId;
use super::chat_edit_cli_support::context_draft;
use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Export a draft as a structured document.
#[derive(Debug, Facet)]
pub struct AgentChatContextExportArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Context draft ID.
    #[facet(figue::positional)]
    pub draft_id: ChatContextDraftId,
}

impl AgentChatContextExportArgs {
    pub(crate) fn invoke(self, rules: &AgentApprovalStore) -> Result<CliOutput> {
        let snapshot = rules.chats().snapshot(self.chat_id)?;
        let draft = context_draft(&snapshot, self.draft_id)?;
        let document = ChatContextDocument {
            source_revision: Some(draft.source_revision),
            messages: draft.messages.clone(),
        };
        Ok(CliOutput::facet(document))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextExportArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextExportArgs,
    ask_by_default: true,
    effects = [Read],
);

use super::ChatContextDocument;
use super::ChatContextDraft;
use super::ChatEdit;
use super::validate_context_messages;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use jiff::Timestamp;
use std::path::PathBuf;

/// Create a draft from a structured document.
#[derive(Debug, Facet)]
pub struct AgentChatContextImportArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// JSON document to import.
    #[facet(figue::positional)]
    pub path: PathBuf,
}

impl AgentChatContextImportArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let bytes = std::fs::read(&self.path)
            .wrap_err_with(|| format!("Reading {}", self.path.display()))?;
        let document: ChatContextDocument = facet_json::from_slice(&bytes)
            .wrap_err_with(|| format!("Decoding {}", self.path.display()))?;
        validate_context_messages(&document.messages)?;
        let store = rules.chats();
        let snapshot = store.snapshot(self.chat_id)?;
        let now = Timestamp::now();
        let draft = ChatContextDraft {
            id: Default::default(),
            source_chat_id: self.chat_id,
            source_revision: document.source_revision.unwrap_or(snapshot.status.revision),
            revision: 1,
            created_at: now,
            updated_at: now,
            author: origin,
            messages: document.messages,
        };
        store.append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::ContextDraftCreated(draft.clone())),
        )?;
        Ok(CliOutput::facet(draft))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextImportArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextImportArgs,
    ask_by_default: true,
    effects = [Write],
);

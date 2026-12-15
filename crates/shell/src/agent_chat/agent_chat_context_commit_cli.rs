use super::ChatContextDraftId;
use super::chat_edit_cli_support::context_draft;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Validate and publish a draft as the exact active context.
#[derive(Debug, Facet)]
pub struct AgentChatContextCommitArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Context draft ID.
    #[facet(figue::positional)]
    pub draft_id: ChatContextDraftId,
    /// Only publish the exact draft revision inspected by the caller.
    #[facet(figue::named, default)]
    pub revision: Option<u32>,
}

impl AgentChatContextCommitArgs {
    pub(crate) fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let snapshot = store.snapshot(self.chat_id)?;
        let draft = context_draft(&snapshot, self.draft_id)?.clone();
        ensure!(
            self.revision
                .is_none_or(|revision| revision == draft.revision),
            "Stale context draft revision"
        );
        ensure!(
            draft.source_chat_id == self.chat_id,
            "Context draft belongs to another chat"
        );
        draft.validate()?;
        let replaced = store.append(
            self.chat_id,
            Some(snapshot.status.revision),
            origin,
            ChatChange::Commit {
                draft: draft.id,
                revision: draft.revision,
            },
        )?;
        let commit = replaced
            .edits
            .last_context_commit
            .ok_or_else(|| eyre::eyre!("Missing commit record"))?;
        Ok(CliOutput::facet(commit))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextCommitArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextCommitArgs,
    ask_by_default: true,
    effects = [Write],
);

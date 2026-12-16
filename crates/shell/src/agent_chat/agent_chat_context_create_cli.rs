use super::ChatContextDraft;
use super::ChatEdit;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;

/// Capture the active context at a revision without attaching to later activity.
#[derive(Debug, Facet)]
pub struct AgentChatContextCreateArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Revision to capture. Defaults to the latest revision.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl AgentChatContextCreateArgs {
    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
        executor: Option<&CloudTerrastodonExecutor>,
    ) -> Result<CliOutput> {
        let caller = executor.map_or_else(
            || CallerPrincipal::from_scope(origin, &Default::default()),
            |e| e.caller().clone(),
        );

        let store = rules.chats();
        let snapshot = store.at(self.chat_id, self.revision)?;
        let draft = ChatContextDraft::new(caller, &snapshot);
        store.append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::ContextDraftCreated(draft.clone())),
        )?;
        Ok(CliOutput::facet(draft))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatContextCreateArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatContextCreateArgs,
    ask_by_default: true,
    effects = [Write],
);

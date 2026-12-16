use crate::AgentApprovalStore;
use crate::agent_chat::*;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
/// Change one message in a detached context. Omit the message ID to append a new message.
#[derive(Debug, Facet)]
pub struct AgentChatContextEditArgs {
    /// Chat ID.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Draft ID.
    #[facet(figue::positional)]
    pub draft_id: ChatContextDraftId,
    /// Existing message to remove or rewrite.
    #[facet(figue::named, default)]
    pub message: Option<ChatMessageId>,
    /// Remove the specified message.
    #[facet(figue::named, default)]
    pub remove: bool,
    /// Replacement text.
    #[facet(figue::named, default)]
    pub text: Option<String>,
    /// Display role. This does not change authorship.
    #[facet(figue::named, default)]
    pub role: Option<OllamaMessageRole>,
    /// Reject an edit based on a stale draft.
    #[facet(figue::named, default)]
    pub revision: Option<u32>,
}
impl AgentChatContextEditArgs {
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
        let snapshot = store.snapshot(self.chat_id)?;
        let draft = snapshot
            .context_draft(self.draft_id)
            .ok_or_else(|| eyre!("Unknown context draft"))?;
        let mut messages = draft.messages.clone();
        if let Some(id) = self.message {
            let i = messages
                .iter()
                .position(|m| m.id == id)
                .ok_or_else(|| eyre!("Unknown message {id}"))?;
            if self.remove {
                ensure!(
                    self.text.is_none() && self.role.is_none(),
                    "Choose removal or replacement"
                );
                messages.remove(i);
            } else {
                ensure!(
                    self.text.is_some() || self.role.is_some(),
                    "Provide --text or --role"
                );
                let entry = &mut messages[i];
                if let Some(text) = self.text {
                    entry.message.content = text;
                }
                if let Some(role) = self.role {
                    entry.message.role = role;
                }
                entry.author = origin;
                entry.created_at = jiff::Timestamp::now();
            }
        } else {
            ensure!(!self.remove, "Provide --message for removal");
            let text = self
                .text
                .ok_or_else(|| eyre!("Provide --text for a new message"))?;
            messages.push(ChatMessage::new(
                origin,
                OllamaMessage::new(self.role.unwrap_or(OllamaMessageRole::User), text),
            ));
        }
        let revised = draft.revised(caller, messages);
        store.append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::ContextDraftUpdated {
                expected_revision: self.revision.unwrap_or(draft.revision),
                draft: revised.clone(),
            }),
        )?;
        Ok(CliOutput::facet(revised))
    }
}
cloud_terrastodon_registry::register_thing!(AgentChatContextEditArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatContextEditArgs,ask_by_default:true,effects=[Write]);

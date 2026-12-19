use super::ChatMessageId;
use super::chat_edit_cli_support::draft;
use super::chat_edit_cli_support::load_images;
use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaMessage;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::path::PathBuf;

/// Revise a draft against the revision the editor read.
#[derive(Debug, Facet)]
pub struct AgentChatDraftEditArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Draft message ID.
    #[facet(figue::positional)]
    pub draft_id: ChatMessageId,
    /// Replacement text. Omit to keep the current text.
    #[facet(figue::named, default)]
    pub text: Option<String>,
    /// Replacement images. Omit to keep the current attachments.
    #[facet(figue::named, default)]
    pub image: Vec<PathBuf>,
    /// Remove every attachment, leaving the text unchanged unless --text is supplied.
    #[facet(figue::named, default)]
    pub clear_images: bool,
    /// Wait for an active editor to release the draft.
    #[facet(figue::named, default)]
    pub wait: bool,
    /// Revision the editor read. Defaults to the revision loaded now.
    #[facet(figue::named, default)]
    pub expected_revision: Option<u32>,
}

impl AgentChatDraftEditArgs {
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
        let images =
            super::chat_edit_cli_support::authorized_paths(&self.image, executor, &caller, rules)
                .await?;

        ensure!(
            self.text.is_some() || !self.image.is_empty() || self.clear_images,
            "Specify replacement text, an image, or both"
        );
        ensure!(
            !self.clear_images || self.image.is_empty(),
            "Choose --clear-images or --image"
        );
        let store = rules.chats();
        let editor = store.lock_draft(self.chat_id, self.draft_id, self.wait)?;
        let snapshot = store.snapshot(self.chat_id)?;
        let current = draft(&snapshot, self.draft_id)?.clone();
        let message = OllamaMessage {
            content: self
                .text
                .unwrap_or_else(|| current.message.message.content.clone()),
            images: if self.clear_images {
                Vec::new()
            } else if self.image.is_empty() {
                current.message.message.images.clone()
            } else {
                load_images(images)?
            },
            ..current.message.message.clone()
        };
        let revised = current.revised(caller, message);
        editor.save(
            origin,
            self.expected_revision.unwrap_or(current.revision),
            revised.clone(),
        )?;
        Ok(CliOutput::facet(revised))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftEditArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftEditArgs,
    ask_by_default: true,
    effects = [Write],
);

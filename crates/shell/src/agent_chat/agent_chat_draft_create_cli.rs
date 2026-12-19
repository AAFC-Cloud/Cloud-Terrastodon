use super::ChatDraft;
use super::ChatEdit;
use super::chat_edit_cli_support::load_images;
use crate::AgentApprovalStore;
use crate::agent_chat::ChatChange;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Compose a new draft message.
#[derive(Debug, Facet)]
pub struct AgentChatDraftCreateArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Draft text.
    #[facet(figue::positional)]
    pub text: String,
    /// Image file to attach. Repeat for multiple images.
    #[facet(figue::named, default)]
    pub image: Vec<PathBuf>,
}

impl AgentChatDraftCreateArgs {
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

        let message = OllamaMessage {
            images: load_images(images)?,
            ..OllamaMessage::new(OllamaMessageRole::User, self.text)
        };
        let draft = ChatDraft::new(caller, message);
        rules.chats().append(
            self.chat_id,
            None,
            origin,
            ChatChange::Edit(ChatEdit::DraftCreated(draft.clone())),
        )?;
        Ok(CliOutput::facet(draft))
    }
}

cloud_terrastodon_registry::register_thing!(AgentChatDraftCreateArgs);
cloud_terrastodon_registry::register_agent_command!(
    AgentChatDraftCreateArgs,
    ask_by_default: true,
    effects = [Write],
);

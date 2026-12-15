use super::*;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

#[derive(Debug, Facet)]
pub struct AgentChatTranscriptArgs {
    /// Chat to address.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Last revision to replay. Defaults to the current revision.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
    /// Choose messages, model, local, summaries or shapes. Defaults to model-visible text.
    #[facet(figue::named, default)]
    pub mode: Option<ChatTranscriptMode>,
    /// Include only these message IDs, in context order.
    #[facet(figue::named, default)]
    pub message: Vec<ChatMessageId>,
    /// Export the last recorded request as JSON instead of a conversation.
    #[facet(figue::named, default)]
    pub request: bool,
    /// Omit tool definitions from request JSON.
    #[facet(figue::named, default)]
    pub omit_tools: bool,
}
impl AgentChatTranscriptArgs {
    pub(super) fn invoke(
        self,
        store: &ChatStore,
        origin: ExecutionOrigin,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let chat = store.at(self.chat_id, self.revision)?.visible_to(origin);
        let text = if self.request {
            ensure!(
                self.mode.is_none() && self.message.is_empty(),
                "--request cannot use a message selection or conversation mode"
            );
            store.request_json(self.chat_id, chat.status.revision, !self.omit_tools)?
        } else {
            ensure!(!self.omit_tools, "--omit-tools requires --request");
            let selected = (!self.message.is_empty()).then(|| self.message.into_iter().collect());
            let mode = self.mode.unwrap_or_default();
            let session = if mode == ChatTranscriptMode::Shapes && origin != ExecutionOrigin::Agent
            {
                Some(store.session(self.chat_id)?)
            } else {
                None
            };
            chat.transcript(mode, selected.as_ref(), session.as_ref(), scope)?
        };
        Ok(CliOutput::facet(text))
    }
}
cloud_terrastodon_registry::register_thing!(AgentChatTranscriptArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatTranscriptArgs, ask_by_default: true, effects = [Read]);

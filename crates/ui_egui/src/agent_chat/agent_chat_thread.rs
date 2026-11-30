use super::agent_approval_policy::AgentApprovalPolicy;
use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_entry::AgentChatEntry;
use super::agent_chat_tool_handler::AgentChatToolHandler;
use super::agent_chat_turn::AgentChatTurn;
use super::agent_chat_turn_event::AgentChatTurnEvent;
use crate::capture_gui_failure::capture_gui_failure;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama::OllamaConversation;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelCapability;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use eframe::egui::Context;
use eyre::Result;
use eyre::ensure;
use std::sync::Arc;
use teamy_tracing::DiagnosticReport;
use tokio::runtime::Handle;
use tokio::sync::Mutex;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TryRecvError;

/// One window-session conversation and its independent composer.
pub(super) struct AgentChatThread {
    pub title: String,
    pub model: OllamaModel,
    pub entries: Vec<AgentChatEntry>,
    pub draft: String,
    pub attachments: Vec<AgentChatAttachment>,
    pub preview: String,
    pub error: Option<DiagnosticReport>,
    pub turn: Option<AgentChatTurn>,
    conversation: Arc<Mutex<OllamaConversation>>,
}

impl AgentChatThread {
    pub(super) const MAX_ATTACHMENTS: usize = 4;

    pub(super) fn new(server: OllamaServerUrl, model: OllamaModel) -> Self {
        let conversation = OllamaConversation::new(server, model.name.clone());
        Self {
            title: "New thread".to_owned(),
            model,
            entries: Vec::new(),
            draft: String::new(),
            attachments: Vec::new(),
            preview: String::new(),
            error: None,
            turn: None,
            conversation: Arc::new(Mutex::new(conversation)),
        }
    }

    fn supports(&self, capability: OllamaModelCapability) -> bool {
        self.model.capabilities.is_empty() || self.model.capabilities.contains(&capability)
    }

    pub(super) fn supports_vision(&self) -> bool {
        self.supports(OllamaModelCapability::Vision)
    }

    pub(super) fn paste_image(&mut self, ctx: &Context) -> Result<()> {
        ensure!(
            self.supports_vision(),
            "this model does not advertise vision"
        );
        ensure!(
            self.attachments.len() < Self::MAX_ATTACHMENTS,
            "at most four images may be attached to each message"
        );
        self.attachments.push(AgentChatAttachment::paste(ctx)?);
        self.error = None;
        Ok(())
    }

    pub(super) fn start(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        ctx: &Context,
        rules: AgentApprovalPolicy,
    ) -> Result<()> {
        ensure!(
            self.turn.is_none(),
            "this thread already has a running turn"
        );
        ensure!(
            !self.draft.trim().is_empty() || !self.attachments.is_empty(),
            "enter a message or attach an image"
        );
        let mut user = OllamaMessage::new(OllamaMessageRole::User, self.draft.clone());
        user.images = self
            .attachments
            .iter()
            .map(|attachment| attachment.image.clone())
            .collect();
        let conversation = Arc::clone(&self.conversation);
        let worker_executor = executor.clone();
        let (tx, events) = mpsc::unbounded_channel();
        let handler = AgentChatToolHandler {
            rules,
            supports_tools: self.supports(OllamaModelCapability::Tools),
            work_cache: cache.clone(),
            events: tx,
            ctx: ctx.clone(),
        };
        let cancellation = tracker.spawn_cancellable(
            executor.cancellation(),
            &Handle::current(),
            "Agent chat reply".to_owned(),
            async move |scope| {
                let executor = worker_executor.with_cancellation_scope(scope);
                // Keep the conversation outside the cancellable task. Dropping
                // a pending turn releases the lock and preserves completed turns.
                let mut conversation = conversation.lock().await;
                let outcome = conversation
                    .send(user, &executor, Some(&handler), |chunk| {
                        if !chunk.message.content.is_empty() {
                            handler.publish(AgentChatTurnEvent::Delta(
                                chunk.message.content.clone(),
                            ))?;
                        }
                        Ok(())
                    })
                    .await
                    .map(|response| response.message.content)
                    .map_err(|error| capture_gui_failure(error, "Agent chat failed"));
                handler.publish(AgentChatTurnEvent::Finished(outcome))
            },
        )?;

        if self.entries.is_empty() {
            let title = self.draft.lines().find(|line| !line.trim().is_empty());
            self.title = title.map_or_else(
                || "Image message".to_owned(),
                |line| line.trim().chars().take(48).collect(),
            );
        }
        let mut text = std::mem::take(&mut self.draft);
        let image_count = self.attachments.len();
        if image_count > 0 {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&format!(
                "{image_count} image{}",
                if image_count == 1 { "" } else { "s" }
            ));
        }
        let mut entry = AgentChatEntry::new("You", text);
        entry.thumbnails = self
            .attachments
            .drain(..)
            .map(|attachment| attachment.thumbnail)
            .collect();
        self.entries.push(entry);
        self.error = None;
        self.turn = Some(AgentChatTurn {
            events,
            cancellation,
            review: None,
        });
        Ok(())
    }

    pub(super) fn decide(&mut self, approved: bool) {
        if let Some(turn) = &mut self.turn
            && let Some(review) = turn.review.take()
            && !turn.cancellation.is_cancelled()
        {
            let _ = review.answer.send(approved);
        }
    }

    pub(super) fn cancel(&mut self) {
        if let Some(turn) = &mut self.turn {
            turn.cancellation
                .request_cancel("Agent chat stopped from the thread");
            // Request cancellation before dropping the review sender so a
            // stopped thread reports cancellation instead of a departed UI.
            turn.review = None;
        }
    }

    pub(super) fn poll(&mut self) {
        let Some(turn) = &mut self.turn else {
            return;
        };
        loop {
            match turn.events.try_recv() {
                Ok(AgentChatTurnEvent::Delta(delta)) => self.preview.push_str(&delta),
                Ok(AgentChatTurnEvent::Tool(message)) => {
                    if !self.preview.is_empty() {
                        self.entries.push(AgentChatEntry::new(
                            "Assistant",
                            std::mem::take(&mut self.preview),
                        ));
                    }
                    self.entries.push(AgentChatEntry::new("Tool", message));
                }
                Ok(AgentChatTurnEvent::Review(review)) if !turn.cancellation.is_cancelled() => {
                    turn.review = Some(review);
                }
                Ok(AgentChatTurnEvent::Review(_)) => {}
                Ok(AgentChatTurnEvent::Finished(outcome)) => {
                    match outcome {
                        Ok(reply) if !reply.is_empty() => {
                            self.entries.push(AgentChatEntry::new("Assistant", reply))
                        }
                        Ok(_) => {}
                        Err(error) => {
                            if !self.preview.is_empty() {
                                self.entries.push(AgentChatEntry::new(
                                    "Assistant",
                                    std::mem::take(&mut self.preview),
                                ));
                            }
                            self.error = Some(error);
                        }
                    }
                    self.preview.clear();
                    self.turn = None;
                    return;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    if !self.preview.is_empty() {
                        self.entries.push(AgentChatEntry::new(
                            "Assistant",
                            std::mem::take(&mut self.preview),
                        ));
                    }
                    if turn.cancellation.is_cancelled() {
                        self.entries
                            .push(AgentChatEntry::new("Stopped", "Reply interrupted"));
                    } else {
                        self.error = Some(capture_gui_failure(
                            eyre::eyre!("agent chat worker ended before returning a reply"),
                            "Agent chat failed",
                        ));
                    }
                    self.turn = None;
                    return;
                }
            }
        }
    }
}

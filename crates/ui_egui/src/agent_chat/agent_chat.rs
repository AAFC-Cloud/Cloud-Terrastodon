use super::agent_approval_policy::AgentApprovalPolicy;
use super::agent_chat_model_catalogue::AgentChatModelCatalogue;
use super::agent_chat_thread::AgentChatThread;
use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_id::PortalTabId;
use eframe::egui::Context;
use std::collections::HashMap;
use std::time::Duration;

/// The threads, model inventory, and approval rules owned by one GUI window.
#[derive(Default)]
pub(crate) struct AgentChat {
    pub(super) threads: Vec<AgentChatThread>,
    pub(super) selected: HashMap<PortalTabId, usize>,
    pub(super) models: AgentChatModelCatalogue,
    pub(super) rules: AgentApprovalPolicy,
}

impl AgentChat {
    pub(crate) fn can_refresh_models(&self) -> bool {
        !self.models.is_loading()
    }

    pub(crate) fn poll(&mut self, ctx: &Context) {
        self.models.poll();
        for thread in &mut self.threads {
            thread.poll();
        }
        // Cancellation can drop a job before it publishes its final event.
        if self.models.is_loading()
            || self.threads.iter().any(|thread| {
                thread
                    .turn
                    .as_ref()
                    .is_some_and(|turn| turn.review.is_none())
            })
        {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }
}

impl MyApp {
    pub(crate) fn refresh_agent_chat_models(&mut self, ctx: &Context) {
        if let Err(error) = self.agent_chat.models.load(
            &self.executor,
            &self.work_cache,
            &self.work_tracker,
            ctx,
            true,
        ) {
            self.agent_chat.models.error =
                Some(capture_gui_failure(error, "Could not list Ollama models"));
        }
    }
}

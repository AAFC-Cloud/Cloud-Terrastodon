use super::agent_chat_account_sign_in::AgentChatAccountSignIn;
use super::agent_chat_model_catalogue::AgentChatModelCatalogue;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_shell_rule_draft::AgentChatShellRuleDraft;
use super::agent_chat_thread::AgentChatThread;
use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_ollama_types::OllamaModelCapability;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookId;
use eframe::egui::Context;
use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::capture::LogBuffer;
use tracing::debug;

/// The threads, model inventory, and approval rules owned by one GUI window.
#[derive(Default)]
pub(crate) struct AgentChat {
    pub(super) pending_reviews: HashMap<
        cloud_terrastodon_shell::AgentChatThreadId,
        (u64, super::durable_review::DurableReview),
    >,
    pub(super) threads: Vec<AgentChatThread>,
    pub(super) selected: HashMap<PortalTabId, usize>,
    pub(super) models: AgentChatModelCatalogue,
    pub(super) rules: Option<AgentApprovalPolicy>,
    pub(super) rules_error: Option<DiagnosticReport>,
    pub(super) decision_log: Option<OperationAuthorizationDecisionLog>,
    pub(super) shell_rule_draft: AgentChatShellRuleDraft,
    pub(super) max_result_tokens_edit: Option<usize>,
    pub(super) unknown_context_tokens_edit: Option<usize>,
    pub(super) prompt_draft: Option<String>,
    pub(super) prompt_error: Option<DiagnosticReport>,
    next_title_refresh: Option<Instant>,
    demo_account: Option<CloudTerrastodonAccountId>,
}

impl AgentChat {
    pub(crate) fn chat_list(&self) -> String {
        let stored = self.approval_store().chats().list().unwrap_or_default();
        self.threads
            .iter()
            .map(|thread| format!("{}  {}", thread.id(), thread.title))
            .chain(stored.iter().map(|s| format!("{}  {}", s.chat_id, s.title)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn export_chat(
        &self,
        id: cloud_terrastodon_shell::AgentChatThreadId,
        context: bool,
        scope: &teamy_cancellation::CancellationScope,
    ) -> eyre::Result<String> {
        if !self.threads.iter().any(|t| t.id() == id) {
            let store = self.approval_store().chats();
            if context {
                use cloud_terrastodon_shell::agent_chat::{ChatChange, ChatProgress};
                let history = store.history(id)?;
                if let Some(request) = history.iter().rev().find_map(|event| match &event.change {
                    ChatChange::Progress(ChatProgress::Requested(body)) => Some(body),
                    _ => None,
                }) {
                    return Ok(facet_json::to_string_pretty(request)?);
                }
                return Ok(facet_json::to_string_pretty(&store.snapshot(id)?.messages)?);
            }
            return Ok(facet_json::to_string_pretty(&store.snapshot(id)?)?);
        }
        let thread = self
            .threads
            .iter()
            .find(|thread| thread.id() == id)
            .ok_or_else(|| eyre::eyre!("No open chat with ID {id}"))?;
        if context {
            thread.raw_ollama_json(self.rules.as_ref(), true)
        } else {
            super::agent_chat_transcript::conversation_text(
                thread,
                super::agent_chat_transcript_mode::AgentChatTranscriptMode::Results,
                None,
                scope,
            )
        }
    }

    pub(crate) fn chat_title(
        &self,
        id: cloud_terrastodon_shell::AgentChatThreadId,
    ) -> Option<&str> {
        self.threads
            .iter()
            .find(|thread| thread.id() == id)
            .map(|thread| thread.title.as_str())
    }
    pub(crate) fn for_demo_account(account_id: CloudTerrastodonAccountId) -> Self {
        Self {
            demo_account: Some(account_id),
            ..Self::default()
        }
    }

    pub(crate) fn approval_store(&self) -> AgentApprovalStore {
        AgentApprovalStore::for_demo_scope(self.demo_account)
    }

    pub(crate) fn decision_log(&mut self) -> OperationAuthorizationDecisionLog {
        if let Some(log) = &self.decision_log {
            return log.clone();
        }
        let path = self.approval_store().decision_log_path();
        let log = match OperationAuthorizationDecisionLog::open_shared(path) {
            Ok(log) => log,
            Err(error) => {
                self.rules_error = Some(capture_gui_failure(
                    error,
                    "Could not open authorization decision log",
                ));
                OperationAuthorizationDecisionLog::in_memory()
            }
        };
        self.decision_log = Some(log.clone());
        log
    }

    pub(crate) fn reload_approvals(&mut self) {
        self.max_result_tokens_edit = None;
        self.unknown_context_tokens_edit = None;
        self.refresh_approval_snapshot();
    }

    pub(crate) fn awaiting_rule_review_count(&self) -> usize {
        self.rules.as_ref().map_or(0, |policy| {
            policy
                .rule_records()
                .iter()
                .filter(|record| {
                    record.current.state == AgentRuleState::DisabledAwaitingReview
                        || (record.current.state == AgentRuleState::Enabled
                            && record.current.diagnostic.is_some())
                })
                .count()
        })
    }

    /// Find or lazily create the paired Agent Chat thread attached to `notebook_id`.
    pub(super) fn ensure_paired_thread(
        &mut self,
        notebook_id: NotebookId,
        title: &str,
        agent_profile_id: &CommandProfileId,
    ) -> Option<usize> {
        if let Some(index) = self
            .threads
            .iter()
            .position(|thread| thread.notebook_id == Some(notebook_id))
        {
            self.threads[index].profile_id = agent_profile_id.clone();
            return Some(index);
        }
        let server = self.models.server.clone()?;
        let model = self
            .models
            .models
            .iter()
            .find(|model| {
                model.remote_model.is_none()
                    && model.remote_host.is_none()
                    && (model.capabilities.is_empty()
                        || model
                            .capabilities
                            .contains(&OllamaModelCapability::Completion))
                    && model.capabilities.contains(&OllamaModelCapability::Tools)
            })
            .or_else(|| {
                self.models.models.iter().find(|model| {
                    model.remote_model.is_none()
                        && model.remote_host.is_none()
                        && (model.capabilities.is_empty()
                            || model
                                .capabilities
                                .contains(&OllamaModelCapability::Completion))
                })
            })?
            .clone();
        let loaded_context = self.models.loaded_context_length(&model.name);
        let prompt_store = self.approval_store().prompt_store();
        let decision_log = self.decision_log();
        match AgentChatThread::new_paired_for_notebook(
            notebook_id,
            title.to_owned(),
            agent_profile_id.clone(),
            server,
            model,
            loaded_context,
            &prompt_store,
            decision_log,
        ) {
            Ok(thread) => {
                self.threads.push(thread);
                Some(self.threads.len() - 1)
            }
            Err(error) => {
                self.rules_error = Some(capture_gui_failure(
                    error,
                    "Could not open paired Agent Chat thread",
                ));
                None
            }
        }
    }

    fn refresh_approval_snapshot(&mut self) {
        match self.approval_store().load() {
            Ok(policy) => {
                self.rules = Some(policy);
                self.rules_error = None;
            }
            Err(error) => {
                self.rules = None;
                self.rules_error =
                    Some(capture_gui_failure(error, "Could not load agent approvals"));
            }
        }
    }

    pub(crate) fn can_refresh_models(&self) -> bool {
        !self.models.is_loading()
    }

    fn poll(
        &mut self,
        ctx: &Context,
        log_capture: &LogBuffer,
        sign_ins: &mut Vec<AgentChatAccountSignIn>,
    ) {
        self.models.poll();
        let now = Instant::now();
        let refresh_titles = self.next_title_refresh.is_none_or(|next| now >= next);
        if !self.threads.is_empty() {
            let next = if refresh_titles {
                let next = now + Duration::from_millis(500);
                self.next_title_refresh = Some(next);
                next
            } else {
                self.next_title_refresh.unwrap_or(now)
            };
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
        let mut rules_changed = false;
        for thread in &mut self.threads {
            thread.model_maximum = self
                .models
                .model_maximum_context(&thread.model)
                .or(thread.model_maximum);
            rules_changed |= thread.poll(log_capture, sign_ins);
            if refresh_titles && let Err(error) = thread.refresh_title() {
                debug!(thread = %thread.id(), %error, "Could not refresh chat title");
            }
        }
        if rules_changed {
            self.refresh_approval_snapshot();
        }
        // Cancellation can drop a job before it publishes its final event.
        if self.models.is_loading()
            || self
                .threads
                .iter()
                .any(|thread| thread.turn.is_some() && !thread.needs_review())
        {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }
}

impl MyApp {
    pub(crate) fn poll_agent_chat(&mut self, ctx: &Context) {
        let mut sign_ins = Vec::new();
        self.agent_chat.poll(ctx, &self.log_capture, &mut sign_ins);
        for thread in &mut self.agent_chat.threads {
            if std::mem::take(&mut thread.title_due) {
                thread.request_title(
                    &self.executor,
                    &self.work_tracker,
                    ctx,
                    self.agent_chat.rules.as_ref(),
                );
            }
        }
        for request in sign_ins {
            if !request.started.is_closed() {
                let result = self.start_agent_account_sign_in(request.sign_in, ctx);
                let _ = request.started.send(result);
            }
        }
    }

    pub(super) fn open_agent_chat_rule_refinement(
        &mut self,
        source_index: usize,
        refinement: AgentChatRuleRefinement,
        ctx: &Context,
    ) {
        let prompt_store = self.agent_chat.approval_store().prompt_store();
        let Some(source) = self.agent_chat.threads.get_mut(source_index) else {
            return;
        };
        let source_notebook_id = source.notebook_id;
        let mut thread =
            match source.refinement_thread(refinement, self.executor.cancellation(), &prompt_store)
            {
                Ok(thread) => thread,
                Err(error) => {
                    source.record_error(capture_gui_failure(
                        error,
                        "Could not open permissions refinement",
                    ));
                    return;
                }
            };
        thread.notebook_id = source_notebook_id;
        thread.start_from_ui(
            &self.executor,
            self.account_authentication_updates.subscribe(),
            &self.work_cache,
            &self.work_tracker,
            self.log_toast_cursor,
            ctx,
        );
        let index = self.agent_chat.threads.len();
        self.agent_chat.threads.push(thread);
        self.agent_chat
            .selected
            .insert(self.tabs.active_id(), index);
        if source_notebook_id.is_none() {
            self.navigate_current_tab(crate::portal_tab_target::PortalTabTarget::Chat {
                id: self.agent_chat.threads[index].id(),
                view: crate::chat_view::ChatView::Conversation,
            });
        }
        ctx.request_repaint();
    }

    pub(crate) fn refresh_agent_chat_models(&mut self, ctx: &Context) {
        self.load_agent_chat_models(ctx, AgentChatModelLoad::Refresh);
    }

    pub(super) fn load_agent_chat_models(&mut self, ctx: &Context, action: AgentChatModelLoad) {
        if let Err(error) = self.agent_chat.models.load(
            &self.executor,
            &self.work_cache,
            &self.work_tracker,
            ctx,
            action,
        ) {
            self.agent_chat.models.record_failure(action, error);
        }
    }
}

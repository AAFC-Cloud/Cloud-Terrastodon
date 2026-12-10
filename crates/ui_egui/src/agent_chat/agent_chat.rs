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
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalStore;
use eframe::egui::Context;
use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;
use teamy_tracing::DiagnosticReport;
use tracing::debug;

/// The threads, model inventory, and approval rules owned by one GUI window.
#[derive(Default)]
pub(crate) struct AgentChat {
    pub(super) threads: Vec<AgentChatThread>,
    pub(super) selected: HashMap<PortalTabId, usize>,
    pub(super) models: AgentChatModelCatalogue,
    pub(super) rules: Option<AgentApprovalPolicy>,
    pub(super) rules_error: Option<DiagnosticReport>,
    pub(super) decision_log: Option<OperationAuthorizationDecisionLog>,
    pub(super) shell_rule_draft: AgentChatShellRuleDraft,
    pub(super) max_result_bytes_edit: Option<usize>,
    pub(super) unknown_context_bytes_edit: Option<usize>,
    pub(super) prompt_draft: Option<String>,
    pub(super) prompt_error: Option<DiagnosticReport>,
    next_title_refresh: Option<Instant>,
    demo_account: Option<CloudTerrastodonAccountId>,
}

impl AgentChat {
    pub(crate) fn for_demo_account(account_id: CloudTerrastodonAccountId) -> Self {
        Self {
            demo_account: Some(account_id),
            ..Self::default()
        }
    }

    pub(super) fn approval_store(&self) -> AgentApprovalStore {
        AgentApprovalStore::for_demo_scope(self.demo_account)
    }

    pub(super) fn decision_log(&mut self) -> OperationAuthorizationDecisionLog {
        if let Some(log) = &self.decision_log {
            return log.clone();
        }
        let path = self.approval_store().decision_log_path();
        let log = match OperationAuthorizationDecisionLog::open(path) {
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
        self.max_result_bytes_edit = None;
        self.unknown_context_bytes_edit = None;
        self.refresh_approval_snapshot();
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

    fn poll(&mut self, ctx: &Context, sign_ins: &mut Vec<AgentChatAccountSignIn>) {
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
            rules_changed |= thread.poll(sign_ins);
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
        self.agent_chat.poll(ctx, &mut sign_ins);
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
        thread.start_from_ui(
            &self.executor,
            self.account_authentication_updates.subscribe(),
            &self.work_cache,
            &self.work_tracker,
            ctx,
        );
        let index = self.agent_chat.threads.len();
        self.agent_chat.threads.push(thread);
        self.agent_chat
            .selected
            .insert(self.tabs.active_id(), index);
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

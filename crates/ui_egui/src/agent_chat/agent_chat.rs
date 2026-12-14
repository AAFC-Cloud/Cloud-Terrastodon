use super::agent_chat_composer::AgentChatComposer;
use super::agent_chat_model_catalogue::AgentChatModelCatalogue;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_shell_rule_draft::AgentChatShellRuleDraft;
use super::chat_updates::ChatUpdates;
use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::AgentRuleState;
use eframe::egui::Context;
use std::collections::HashMap;
use std::time::Duration;
use teamy_tracing::DiagnosticReport;

/// Live views, model inventory, and approval rules owned by one GUI window.
#[derive(Default)]
pub(crate) struct AgentChat {
    pub(super) completed_reviews: HashMap<
        cloud_terrastodon_shell::agent_chat::ChatCallId,
        super::agent_chat_pipeline_review::AgentChatPipelineReview,
    >,
    pub(super) pending_reviews: HashMap<
        cloud_terrastodon_shell::AgentChatThreadId,
        (u64, super::durable_review::DurableReview),
    >,
    pub(super) composers: HashMap<AgentChatThreadId, AgentChatComposer>,
    pub(super) live: ChatUpdates,
    pub(super) titles: HashMap<AgentChatThreadId, String>,
    pub(super) selected: HashMap<PortalTabId, AgentChatThreadId>,
    pub(super) models: AgentChatModelCatalogue,
    pub(super) rules: Option<AgentApprovalPolicy>,
    pub(super) rules_error: Option<DiagnosticReport>,
    pub(super) decision_log: Option<OperationAuthorizationDecisionLog>,
    pub(super) shell_rule_draft: AgentChatShellRuleDraft,
    pub(super) max_result_tokens_edit: Option<usize>,
    pub(super) unknown_context_tokens_edit: Option<usize>,
    pub(super) prompt_draft: Option<String>,
    pub(super) prompt_error: Option<DiagnosticReport>,
    demo_account: Option<CloudTerrastodonAccountId>,
}

impl AgentChat {
    pub(crate) fn chat_list(&self) -> String {
        let stored = self.approval_store().chats().list().unwrap_or_default();
        stored
            .iter()
            .map(|s| format!("{}  {}", s.chat_id, s.title))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn export_chat(
        &self,
        id: cloud_terrastodon_shell::AgentChatThreadId,
        context: bool,
        _scope: &teamy_cancellation::CancellationScope,
    ) -> eyre::Result<String> {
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
        Ok(facet_json::to_string_pretty(&store.snapshot(id)?)?)
    }
    pub(crate) fn chat_title(&self, id: AgentChatThreadId) -> Option<&str> {
        self.titles.get(&id).map(String::as_str)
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
}

impl MyApp {
    pub(crate) fn poll_agent_chat(&mut self, ctx: &Context) {
        self.agent_chat.models.poll();
        if self.agent_chat.models.is_loading() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        let sign_ins = self.agent_chat.live.poll(&self.log_capture);
        for request in sign_ins {
            if !request.started.is_closed() {
                let result = self.start_agent_account_sign_in(request.sign_in, ctx);
                let _ = request.started.send(result);
            }
        }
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

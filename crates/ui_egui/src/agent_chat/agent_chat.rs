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
use cloud_terrastodon_shell::agent_chat::ChatDraft;
use cloud_terrastodon_shell::agent_chat::ChatDraftLock;
use cloud_terrastodon_shell::agent_chat::ChatMessageId;
use eframe::egui::Context;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use teamy_tracing::DiagnosticReport;

// Only the visible editor owns a strong reference. Workers may return the
// acquired lock or failed save to that editor, but cannot recreate it.
type DraftSlot = Arc<Mutex<Option<(ChatDraftLock, ChatDraft)>>>;

/// Live views, model inventory, and approval rules owned by one GUI window.
#[derive(Default)]
pub(crate) struct AgentChat {
    pub(super) editors: HashMap<(PortalTabId, AgentChatThreadId, ChatMessageId), DraftSlot>,
    pub(crate) follow_latest: HashMap<PortalTabId, AgentChatThreadId>,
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
    pub(crate) rules: Option<AgentApprovalPolicy>,
    pub(super) rules_generation: u64,
    pub(super) loaded_generation: u64,
    pub(super) rules_error: Option<DiagnosticReport>,
    pub(crate) decision_log: Option<OperationAuthorizationDecisionLog>,
    pub(super) shell_rule_draft: AgentChatShellRuleDraft,
    pub(super) max_result_tokens_edit: Option<usize>,
    pub(super) unknown_context_tokens_edit: Option<usize>,
    pub(super) prompt: Option<cloud_terrastodon_shell::SystemPromptSelection>,
    pub(super) prompt_job: Option<
        std::sync::mpsc::Receiver<eyre::Result<cloud_terrastodon_shell::SystemPromptSelection>>,
    >,
    pub(super) creating:
        Option<std::sync::mpsc::Receiver<eyre::Result<crate::portal_tab_target::PortalTabTarget>>>,
    approval_job: Option<std::sync::mpsc::Receiver<eyre::Result<AgentApprovalPolicy>>>,
    pub(super) prompt_draft: Option<String>,
    pub(super) prompt_error: Option<DiagnosticReport>,
    demo_account: Option<CloudTerrastodonAccountId>,
}

impl AgentChat {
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

    pub(crate) fn decision_log(
        &mut self,
        ui: &mut eframe::egui::Ui,
    ) -> Option<OperationAuthorizationDecisionLog> {
        if self.decision_log.is_none() {
            let path = self.approval_store().decision_log_path();
            let key = eframe::egui::Id::new(("decision-log", &path));
            match crate::background_load::load(ui, key, 0, Duration::MAX, move |_| {
                OperationAuthorizationDecisionLog::open_shared(path).map(std::sync::Arc::new)
            }) {
                Ok(Some(log)) => self.decision_log = Some(log.as_ref().clone()),
                Ok(None) => return None,
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                    return None;
                }
            }
        }
        self.decision_log.clone()
    }

    pub(crate) fn reload_approvals(&mut self) {
        self.max_result_tokens_edit = None;
        self.unknown_context_tokens_edit = None;
        self.rules = None;
        self.rules_error = None;
    }

    pub(super) fn update_rules(
        &mut self,
        ui: &eframe::egui::Ui,
        work: impl FnOnce(AgentApprovalStore) -> eyre::Result<AgentApprovalPolicy> + Send + 'static,
    ) {
        let store = self.approval_store();
        self.loaded_generation = store.generation();
        self.approval_job = Some(crate::background_load::launch(ui, move || work(store)));
    }

    pub(super) fn poll_rules(&mut self, ui: &mut eframe::egui::Ui) {
        if let Some(result) = crate::background_load::receive(&mut self.approval_job) {
            match result {
                Ok(policy) => {
                    self.rules_generation = self.rules_generation.wrapping_add(1);
                    self.rules = Some(policy);
                    self.rules_error = None;
                }
                Err(error) => {
                    self.rules_error = Some(capture_gui_failure(
                        error,
                        "Could not update agent approvals",
                    ))
                }
            }
        }
        if self.approval_job.is_none()
            && ((self.rules.is_none() && self.rules_error.is_none())
                || self.loaded_generation != self.approval_store().generation())
        {
            self.update_rules(ui, |store| store.load());
        }
        if self.approval_job.is_some() {
            ui.disable();
        }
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

impl AgentChat {
    pub(crate) fn retain_visible_editors(&mut self, tabs: &crate::portal_tabs::PortalTabs) {
        use crate::chat_view::ChatView;
        use crate::portal_tab_target::PortalTabTarget;
        self.editors.retain(|(tab, id, _), _| {
    let Some(current) = tabs.tab(*tab) else {return false;};
    tabs.pane_active(current.pane) == Some(*tab)
        && matches!(current.target(), PortalTabTarget::Chat { id: active, view: ChatView::Drafts } if active == id)
});
        self.follow_latest.retain(|tab, _| tabs.tab(*tab).is_some());
    }
}

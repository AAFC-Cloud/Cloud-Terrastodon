use super::agent_chat_composer::AgentChatComposer;
use super::agent_chat_model_catalogue::AgentChatModelCatalogue;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_shell_rule_draft::AgentChatShellRuleDraft;
use super::chat_updates::ChatUpdates;
use super::durable_review::DurableReview;
use super::durable_tool_call_card::DurableToolCallCard;
use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::agent_chat::ChatCallId;
use cloud_terrastodon_shell::agent_chat::ChatDraft;
use cloud_terrastodon_shell::agent_chat::ChatDraftLock;
use cloud_terrastodon_shell::agent_chat::ChatMessageId;
use eframe::egui::Context;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

// Only the visible editor owns a strong reference. Workers may return the
// acquired lock or failed save to that editor, but cannot recreate it.
type DraftSlot = Arc<Mutex<Option<(ChatDraftLock, ChatDraft)>>>;

/// Live views, model inventory, and approval rules owned by one GUI window.
#[derive(Default)]
pub(crate) struct AgentChat {
    pub(super) editors: HashMap<(PortalTabId, AgentChatThreadId, ChatMessageId), DraftSlot>,
    pub(crate) follow_latest: HashMap<PortalTabId, AgentChatThreadId>,
    pub(super) completed_reviews: HashMap<(PortalTabId, ChatCallId), DurableToolCallCard>,
    pub(super) pending_reviews:
        HashMap<(PortalTabId, AgentChatThreadId), (u64, u64, DurableReview)>,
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
    approval_job: Option<Receiver<eyre::Result<(AgentApprovalPolicy, u64)>>>,
    pub(super) prompt_draft: Option<String>,
    pub(super) prompt_error: Option<DiagnosticReport>,
    scoped_store: Option<AgentApprovalStore>,
}

impl AgentChat {
    pub(crate) fn chat_title(&self, id: AgentChatThreadId) -> Option<&str> {
        self.titles.get(&id).map(String::as_str)
    }
    pub(crate) fn for_demo_account(account_id: CloudTerrastodonAccountId) -> Self {
        Self {
            scoped_store: Some(AgentApprovalStore::for_demo_scope(Some(account_id))),
            ..Self::default()
        }
    }

    pub(crate) fn approval_store(&self) -> AgentApprovalStore {
        self.scoped_store
            .clone()
            .unwrap_or_else(AgentApprovalStore::app_home)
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
        if self.approval_job.is_some() {
            return;
        }
        self.approval_job = Some(crate::background_load::launch(ui, move || {
            let policy = work(store.clone())?;
            Ok((policy, store.generation()))
        }));
    }

    pub(super) fn poll_rules(
        &mut self,
        ctx: &Context,
        tracker: &AppWorkTracker,
        scope: &CancellationScope,
    ) {
        if let Some(result) = crate::background_load::receive(&mut self.approval_job) {
            match result {
                Ok((policy, generation)) => {
                    self.loaded_generation = generation;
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
            let store = self.approval_store();
            self.loaded_generation = store.generation();
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            match crate::background_load::spawn_read(
                tracker,
                scope,
                "Loading chat approvals",
                move || {
                    let generation = store.generation();
                    let _ = tx.send(store.load().map(|policy| (policy, generation)));
                    ctx.request_repaint();
                },
            ) {
                Ok(()) => self.approval_job = Some(rx),
                Err(error) => {
                    self.rules_error =
                        Some(capture_gui_failure(error, "Could not load chat approvals"))
                }
            }
        }
    }

    pub(super) fn ready_rules(&self) -> Option<&AgentApprovalPolicy> {
        self.rules
            .as_ref()
            .filter(|_| self.approval_job.is_none() && self.rules_error.is_none())
    }

    pub(super) fn show_rules_status(&self, ui: &mut Ui) {
        if self.approval_job.is_some() || (self.rules.is_none() && self.rules_error.is_none()) {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.rules.is_some() {
                    "Updating chat approvals…"
                } else {
                    "Loading chat approvals…"
                });
            });
        } else if let Some(error) = &self.rules_error {
            ui.collapsing(
                "Could not load approvals. Reload in Rules & Profiles.",
                |ui| DiagnosticReportView::new(error).show(ui),
            );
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
            let Some(current) = tabs.tab(*tab) else {
                return false;
            };
            tabs.pane_active(current.pane) == Some(*tab)
                && matches!(current.target(), PortalTabTarget::Chat { id: active, view: ChatView::Drafts } if active == id)
        });
        self.completed_reviews
            .retain(|(tab, _), _| tabs.tab(*tab).is_some());
        self.pending_reviews
            .retain(|(tab, _), _| tabs.tab(*tab).is_some());
        self.follow_latest.retain(|tab, _| tabs.tab(*tab).is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::super::agent_chat_ui::show_agent_chat_navigation;
    use super::*;
    use crate::portal_page::PortalPage;
    use crate::portal_tab_open::PortalTabOpen;
    use crate::portal_tab_target::PortalTabTarget;
    use crate::sidebar_state::SidebarState;
    use eframe::egui::Event;
    use eframe::egui::RawInput;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn save_publishes_once_without_reloading() -> eyre::Result<()> {
        use std::time::Duration;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let mut chat = AgentChat {
            scoped_store: Some(store.clone()),
            ..Default::default()
        };
        let ctx = Context::default();
        let tracker = AppWorkTracker::new();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    chat.update_rules(ui, |store| {
                        store.update_settings(|s| s.force_approval = true)
                    });
                });
                output.textures_delta.clear();
                tokio::time::timeout(Duration::from_secs(5), async {
                    while chat.rules_generation == 0 {
                        chat.poll_rules(&ctx, &tracker, &scope);
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                chat.poll_rules(&ctx, &tracker, &scope);
                assert!(chat.ready_rules().unwrap().settings.force_approval);
                assert_eq!(chat.loaded_generation, store.generation());
                assert_eq!(chat.rules_generation, 1);
                assert!(tracker.is_empty()?);
                tracker.finish(&scope).await
            })
            .await
    }

    #[test]
    fn pending_approvals_leave_chat_navigation_enabled() -> eyre::Result<()> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut chat = AgentChat {
            approval_job: Some(receiver),
            ..AgentChat::default()
        };
        let ctx = Context::default();
        ctx.enable_accesskit();
        let tracker = AppWorkTracker::new();
        CancellationToken::new().with_scope(|scope| {
            let mut sidebar = SidebarState::expanded();
            let mut frame = |events| {
                let mut destination = None;
                let mut output = ctx.run_ui(
                    RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        chat.poll_rules(ui.ctx(), &tracker, &scope);
                        assert!(chat.ready_rules().is_none());
                        destination = show_agent_chat_navigation(
                            ui,
                            PortalPage::AgentChat,
                            &mut sidebar,
                            0,
                            &PortalTabTarget::Page(PortalPage::AgentChat),
                        );
                        chat.show_rules_status(ui);
                    },
                );
                output.textures_delta.clear();
                (output, destination)
            };
            let tree = frame(vec![]).0.platform_output.accesskit_update.unwrap();
            let (models, _) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Models"))
                .unwrap();
            let (_, destination) = frame(vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *models,
                data: None,
            })]);
            assert!(matches!(
                destination,
                Some(PortalTabOpen::Current(PortalTabTarget::Page(
                    PortalPage::AgentChatModels
                )))
            ));
            chat.rules = Some(AgentApprovalPolicy::default());
            assert!(chat.ready_rules().is_none());
            chat.loaded_generation = chat.approval_store().generation();
            sender
                .send(Ok((AgentApprovalPolicy::default(), chat.loaded_generation)))
                .unwrap();
            chat.poll_rules(&ctx, &tracker, &scope);
            assert!(chat.ready_rules().is_some());
            eyre::Ok(())
        })
    }
}

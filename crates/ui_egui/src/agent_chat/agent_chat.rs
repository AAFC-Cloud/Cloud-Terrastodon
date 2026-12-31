use super::agent_chat_composer::AgentChatComposer;
use super::agent_chat_model_catalogue::AgentChatModelCatalogue;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_shell_rule_draft::AgentChatShellRuleDraft;
use super::chat_updates::ChatUpdates;
use super::durable_review::DurableReview;
use super::durable_tool_call_card::DurableToolCallCard;
use crate::app::MyApp;
use crate::background_load;
use crate::capture_gui_failure::capture_gui_failure;
use crate::chat_view::ChatView;
use crate::diagnostic_page::show_diagnostic;
use crate::journal_inventory::JournalInventory;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::SystemPromptSelection;
use cloud_terrastodon_shell::agent_chat::ChatCallId;
use cloud_terrastodon_shell::agent_chat::ChatDraft;
use cloud_terrastodon_shell::agent_chat::ChatDraftLock;
use cloud_terrastodon_shell::agent_chat::ChatInventory;
use cloud_terrastodon_shell::agent_chat::ChatMessageId;
use cloud_terrastodon_shell::agent_chat::ChatSnapshot;
use cloud_terrastodon_shell::agent_chat::ChatStatus;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;

// Only the visible editor owns a strong reference. Workers may return the
// acquired lock or failed save to that editor, but cannot recreate it.
type DraftSlot = Arc<Mutex<Option<(ChatDraftLock, ChatDraft)>>>;
type RuleDraftKey = (CommandProfileId, Option<AgentRuleId>);
type RuleUpdate = Box<dyn FnOnce(AgentApprovalStore) -> eyre::Result<AgentApprovalPolicy> + Send>;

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
    pub(super) inventory: JournalInventory<AgentChatThreadId>,
    pub(crate) headers: HashMap<AgentChatThreadId, (String, CommandProfileId)>,
    pub(crate) selected: HashMap<PortalTabId, AgentChatThreadId>,
    pub(super) models: AgentChatModelCatalogue,
    pub(crate) rules: Option<AgentApprovalPolicy>,
    pub(crate) rules_generation: u64,
    pub(super) loaded_generation: u64,
    pub(super) rules_error: Option<DiagnosticReport>,
    pub(crate) decision_log: Option<OperationAuthorizationDecisionLog>,
    pub(super) shell_rule_drafts: HashMap<RuleDraftKey, AgentChatShellRuleDraft>,
    pub(super) max_result_tokens_edit: Option<usize>,
    pub(super) unknown_context_tokens_edit: Option<usize>,
    pub(super) prompt: Option<SystemPromptSelection>,
    pub(super) prompt_job: Option<Receiver<eyre::Result<SystemPromptSelection>>>,
    pub(super) creating: Option<Receiver<eyre::Result<(PortalTabTarget, bool)>>>,
    pub(super) creating_drops: Vec<PathBuf>,
    pub(super) creating_error: Option<DiagnosticReport>,
    approval_job: Option<Receiver<eyre::Result<(AgentApprovalPolicy, u64)>>>,
    approval_queue: VecDeque<RuleUpdate>,
    // The rule editor submits only when idle and stays disabled through completion.
    pub(super) saving_shell_rule: Option<RuleDraftKey>,
    pub(super) prompt_draft: Option<String>,
    pub(super) prompt_error: Option<DiagnosticReport>,
    scoped_store: Option<AgentApprovalStore>,
}

impl AgentChat {
    pub(crate) fn chat_title(&self, id: AgentChatThreadId) -> Option<&str> {
        self.headers.get(&id).map(|(title, _)| title.as_str())
    }

    pub(super) fn remember_header(&mut self, ctx: &Context, status: &ChatStatus) {
        if self
            .headers
            .get(&status.chat_id)
            .is_none_or(|(title, profile)| title != &status.title || profile != &status.profile)
        {
            self.headers.insert(
                status.chat_id,
                (status.title.clone(), status.profile.clone()),
            );
            // Shell draws the rail before the conversation receives its snapshot.
            ctx.request_repaint();
        }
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
        ui: &mut Ui,
    ) -> Option<OperationAuthorizationDecisionLog> {
        if self.decision_log.is_none() {
            let path = self.approval_store().decision_log_path();
            let key = Id::new(("decision-log", &path));
            match background_load::load(ui, key, 0, Duration::MAX, move |_| {
                OperationAuthorizationDecisionLog::open_shared(path).map(Arc::new)
            }) {
                Ok(Some(log)) => self.decision_log = Some(log.as_ref().clone()),
                Ok(None) => {
                    ui.weak("Loading permissions...");
                    return None;
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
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
        ui: &Ui,
        work: impl FnOnce(AgentApprovalStore) -> eyre::Result<AgentApprovalPolicy> + Send + 'static,
    ) {
        self.approval_queue.push_back(Box::new(work));
        self.start_next_update(ui.ctx());
    }

    fn start_next_update(&mut self, ctx: &Context) {
        if self.approval_job.is_none()
            && let Some(work) = self.approval_queue.pop_front()
        {
            let store = self.approval_store();
            self.approval_job = Some(background_load::launch_context(ctx, move || {
                let policy = work(store.clone())?;
                Ok((policy, store.generation()))
            }));
        }
    }

    pub(crate) fn poll_rules(
        &mut self,
        ctx: &Context,
        tracker: &AppWorkTracker,
        scope: &CancellationScope,
    ) {
        if let Some(result) = background_load::receive(&mut self.approval_job) {
            let saved_draft = std::mem::take(&mut self.saving_shell_rule);
            match result {
                Ok((policy, generation)) => {
                    self.loaded_generation = generation;
                    self.rules_generation = self.rules_generation.wrapping_add(1);
                    self.rules = Some(policy);
                    if let Some(key) = saved_draft {
                        self.shell_rule_drafts.remove(&key);
                    }
                }
                Err(error) => {
                    if let Some(key) = saved_draft
                        && let Some(draft) = self.shell_rule_drafts.get_mut(&key)
                    {
                        // A failed save may reflect a changed read directory.
                        draft.expression_check = Default::default();
                    }
                    self.rules_error = Some(capture_gui_failure(
                        error,
                        "Could not update agent approvals",
                    ))
                }
            }
            // A later success must not hide a failed edit. Reload clears the report.
            self.start_next_update(ctx);
        }
        if self.approval_job.is_none()
            && ((self.rules.is_none() && self.rules_error.is_none())
                || self.loaded_generation != self.approval_store().generation())
        {
            let store = self.approval_store();
            self.loaded_generation = store.generation();
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            match background_load::spawn_read(tracker, scope, "Loading chat approvals", move || {
                let generation = store.generation();
                let _ = tx.send(store.load().map(|policy| (policy, generation)));
                ctx.request_repaint();
            }) {
                Ok(()) => self.approval_job = Some(rx),
                Err(error) => {
                    self.rules_error =
                        Some(capture_gui_failure(error, "Could not load chat approvals"))
                }
            }
        }
    }

    pub(crate) fn ready_rules(&self) -> Option<&AgentApprovalPolicy> {
        self.rules
            .as_ref()
            .filter(|_| self.approval_job.is_none() && self.rules_error.is_none())
    }

    pub(super) fn updating_rules(&self) -> bool {
        self.approval_job.is_some()
    }

    pub(crate) fn show_rules_status(&self, ui: &mut Ui) {
        if self.updating_rules() || (self.rules.is_none() && self.rules_error.is_none()) {
            ui.weak(if self.rules.is_some() {
                "Updating chat approvals..."
            } else {
                "Loading chat approvals..."
            });
        }
        if let Some(error) = &self.rules_error {
            ui.collapsing(
                "Could not update approvals. Reload in Rules & Profiles.",
                |ui| show_diagnostic(ui, error),
            );
        }
    }

    pub(crate) fn awaiting_rule_review_count(&self) -> usize {
        self.rules.as_ref().map_or(0, |policy| {
            policy
                .profile_ids()
                .into_iter()
                .flatten()
                .filter_map(|id| policy.profile_records(&id).ok())
                .flatten()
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
        if let Some(deleted) = self.agent_chat.inventory.poll() {
            background_load::forget::<ChatInventory>(
                ctx,
                Id::new((
                    "durable-chat-inventory",
                    self.agent_chat.approval_store().chats().directory(),
                )),
            );
            self.tabs.redirect_deleted(
                |target| matches!(target, PortalTabTarget::Chat { id, .. } if deleted.contains(id)),
            );
            let chat = &mut self.agent_chat;
            chat.selected.retain(|_, id| !deleted.contains(id));
            chat.follow_latest.retain(|_, id| !deleted.contains(id));
            chat.pending_reviews
                .retain(|(_, id), _| !deleted.contains(id));
            chat.editors.retain(|(_, id, _), _| !deleted.contains(id));
            for id in deleted {
                chat.headers.remove(&id);
                chat.composers.remove(&id);
                chat.live.previews.remove(&id);
                background_load::forget::<ChatSnapshot>(ctx, Id::new(("chat-projection", id)));
            }
        }
        // Keep draining accepted writes after the user navigates away from Agent Chat.
        if self.agent_chat.updating_rules() {
            self.agent_chat
                .poll_rules(ctx, &self.work_tracker, self.executor.cancellation());
        }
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
    pub(crate) fn retain_visible_editors(&mut self, tabs: &PortalTabs) {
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
        self.selected.retain(|tab, _| tabs.tab(*tab).is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::super::agent_chat_rule_reviews::show_rules;
    use super::*;
    use crate::portal_page::PortalPage;
    use crate::portal_tab_open::PortalTabOpen;
    use crate::shell_navigation::show_sidebar;
    use crate::sidebar_state::SidebarState;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn same_frame_saves_publish_in_order_without_reloading() -> eyre::Result<()> {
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
                        store.update_settings(|s| s.max_result_tokens = 513)
                    });
                    chat.update_rules(ui, |store| {
                        let policy = store.load()?;
                        eyre::ensure!(
                            policy.settings.max_result_tokens == 513,
                            "Second save ran first"
                        );
                        store.update_settings(|s| s.unknown_context_tokens = 1024)
                    });
                });
                output.textures_delta.clear();
                tokio::time::timeout(Duration::from_secs(5), async {
                    while chat.updating_rules() {
                        chat.poll_rules(&ctx, &tracker, &scope);
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                chat.poll_rules(&ctx, &tracker, &scope);
                let saved = store.load()?;
                assert_eq!(saved.settings.max_result_tokens, 513);
                assert_eq!(saved.settings.unknown_context_tokens, 1024);
                assert_eq!(chat.ready_rules().unwrap().settings, saved.settings);
                assert_eq!(chat.loaded_generation, store.generation());
                assert_eq!(chat.rules_generation, 2);
                assert!(tracker.is_empty()?);
                tracker.finish(&scope).await
            })
            .await
    }

    #[tokio::test]
    async fn failed_proposal_preserves_the_draft_until_a_successful_retry() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let blocked = directory.path().join("file-instead-of-directory");
        std::fs::write(&blocked, "")?;
        let id = "allow-echo";
        let description = "Allow echo";
        let source = r#"if { $request.operation | is '"cloud_terrastodon_shell::echo_command::EchoCommand"' } { permit --timeout 30s --any-args }"#;
        let draft = AgentChatShellRuleDraft {
            id: id.into(),
            description: description.into(),
            expression: source.into(),
            ..Default::default()
        };
        let key = (CommandProfileId::base(), None);
        let mut chat = AgentChat {
            scoped_store: Some(AgentApprovalStore::new(blocked)),
            rules: Some(AgentApprovalStore::new(directory.path().into()).load()?),
            shell_rule_drafts: HashMap::from([(key.clone(), draft)]),
            ..Default::default()
        };
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.0);
        let frame = |chat: &mut AgentChat, events| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 1600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    show_rules(ui, chat, &key.0, None);
                },
            );
            output.textures_delta.clear();
            output
        };
        let click = |chat: &mut AgentChat, label: &str| {
            let pos = frame(chat, vec![])
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        let center = text.visual_bounding_rect().center();
                        clipped.clip_rect.contains(center).then_some(center)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"));
            for pressed in [true, false] {
                frame(
                    chat,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        let tracker = AppWorkTracker::new();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let drain = async |chat: &mut AgentChat| {
                    tokio::time::timeout(Duration::from_secs(5), async {
                        while chat.updating_rules() {
                            chat.poll_rules(&ctx, &tracker, &scope);
                            tokio::task::yield_now().await;
                        }
                    })
                    .await
                };
                let save = async |chat: &mut AgentChat| {
                    tokio::time::timeout(Duration::from_secs(5), async {
                        while frame(chat, vec![]).shapes.iter().any(|shape| {
                            matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "Checking rule…")
                        }) {
                            tokio::task::yield_now().await;
                        }
                    }).await?;
                    click(chat, "Save rule proposal");
                    eyre::Ok(())
                };
                click(&mut chat, "Add shell rule");
                save(&mut chat).await?;
                assert!(chat.updating_rules());
                assert_eq!(chat.shell_rule_drafts[&key].expression, source);
                drain(&mut chat).await?;
                assert!(chat.rules_error.is_some());
                assert_eq!(chat.shell_rule_drafts[&key].id, id);
                assert_eq!(chat.shell_rule_drafts[&key].description, description);
                assert_eq!(chat.shell_rule_drafts[&key].expression, source);

                chat.scoped_store = Some(AgentApprovalStore::new(directory.path().into()));
                click(&mut chat, "Reload approvals");
                chat.poll_rules(&ctx, &tracker, &scope);
                drain(&mut chat).await?;
                save(&mut chat).await?;
                assert!(chat.updating_rules());
                assert_eq!(chat.shell_rule_drafts[&key].expression, source);
                drain(&mut chat).await?;
                assert!(
                    chat.ready_rules()
                        .unwrap()
                        .rule_records()
                        .iter()
                        .any(|record| record.id.as_str() == id)
                );
                assert!(!chat.shell_rule_drafts.contains_key(&key));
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
                        destination = show_sidebar(
                            ui,
                            &mut sidebar,
                            &PortalTabTarget::Page(PortalPage::AgentChat),
                            &chat,
                            None,
                            None,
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

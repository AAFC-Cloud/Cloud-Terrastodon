use crate::app::MyApp;
use crate::chat_view::ChatView;
use crate::portal_page::PortalPage;
use crate::portal_tab::PortalTabCloudExt;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::registry_view::RegistryView;
use crate::ui_appearance_patch::UiAppearancePatch;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use crate::window_capture::WindowCapture;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_shell::NotebookHostRequest;
use cloud_terrastodon_shell::PortalTabUiPatch;
use cloud_terrastodon_shell::SemanticAction;
use cloud_terrastodon_shell::SemanticActionKind;
use cloud_terrastodon_shell::WindowAction;
use cloud_terrastodon_shell::WindowReply;
use cloud_terrastodon_shell::WindowRequest;
use eframe::egui::Context;
use eframe::egui::ViewportCommand;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use std::sync::Arc;
use std::sync::OnceLock;
use tokio::sync::mpsc;

type PreparedAction = Box<dyn FnOnce(&mut MyApp, &Context) -> Result<String> + Send>;
type Completion = Box<dyn FnOnce(&mut MyApp, &Context) + Send>;
pub(crate) struct WindowControl {
    completed: mpsc::UnboundedReceiver<Completion>,
    deliver: mpsc::UnboundedSender<Completion>,
    ctx: Arc<OnceLock<Context>>,
    requests: mpsc::Receiver<WindowRequest>,
}

impl WindowControl {
    pub(crate) fn channel() -> (Self, mpsc::Sender<WindowRequest>) {
        let (queue, requests) = mpsc::channel(8);
        let (deliver, completed) = mpsc::unbounded_channel();
        (
            Self {
                ctx: Arc::default(),
                requests,
                deliver,
                completed,
            },
            queue,
        )
    }

    pub(crate) fn start() -> Self {
        let (control, queue) = Self::channel();
        let wake = control.ctx.clone();
        tokio::spawn(async move {
            let repaint = Arc::new(move || {
                if let Some(ctx) = wake.get() {
                    ctx.request_repaint();
                }
            });
            if let Err(error) = cloud_terrastodon_shell::serve_window(queue, repaint).await {
                tracing::warn!(%error, "Window control unavailable");
            }
        });
        control
    }
}

impl MyApp {
    pub(crate) fn poll_window_control(&mut self, ctx: &Context) {
        self.window_control.ctx.get_or_init(|| ctx.clone());
        self.window_events.observe(&self.tabs);
        while let Ok(finish) = self.window_control.completed.try_recv() {
            finish(self, ctx);
            self.window_events.observe(&self.tabs);
        }
        while let Ok((action, reply)) = self.window_control.requests.try_recv() {
            if reply.is_closed() {
                continue;
            }
            match action {
                WindowAction::Capture { region } => {
                    WindowCapture::request(ctx, region, reply);
                    continue;
                }
                WindowAction::Events { after } => {
                    let _ = reply.send(WindowReply::Events(self.window_events.after(after)));
                    continue;
                }
                action @ (WindowAction::Notebook { .. }
                | WindowAction::Chats
                | WindowAction::History { .. }
                | WindowAction::Navigate { .. }) => {
                    let rules = self.agent_chat.approval_store();
                    let notebooks = self.notebooks.store().clone();
                    let deliver = self.window_control.deliver.clone();
                    let wake = ctx.clone();
                    tokio::task::spawn_blocking(move || {
                        match Self::prepare_action(action, &rules, &notebooks) {
                            Ok(work) => {
                                let _ = deliver.send(Box::new(move |app, ctx| {
                                    if !reply.is_closed() {
                                        let result = if app.notebooks.store().directory()
                                            != notebooks.directory()
                                        {
                                            WindowReply::Error("Workspace changed".into())
                                        } else {
                                            match work(app, ctx) {
                                                Ok(text) => WindowReply::Text(text),
                                                Err(e) => WindowReply::Error(format!("{e:#}")),
                                            }
                                        };
                                        let _ = reply.send(result);
                                    }
                                }));
                                wake.request_repaint();
                            }
                            Err(e) => {
                                let _ = reply.send(WindowReply::Error(format!("{e:#}")));
                            }
                        }
                    });
                }
                action => {
                    let result = match self.window_action(ctx, action) {
                        Ok(text) => WindowReply::Text(text),
                        Err(error) => WindowReply::Error(format!("{error:#}")),
                    };
                    let _ = reply.send(result);
                    self.window_events.observe(&self.tabs);
                }
            }
        }
    }

    fn prepare_action(
        action: WindowAction,
        rules: &cloud_terrastodon_shell::AgentApprovalStore,
        notebooks: &cloud_terrastodon_shell::NotebookStore,
    ) -> Result<PreparedAction> {
        let store = rules.chats();
        match action {
            WindowAction::Chats => {
                let text = store
                    .list()?
                    .into_iter()
                    .map(|row| format!("{}  {}", row.chat_id, row.title))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(Box::new(move |_, _| Ok(text)))
            }
            WindowAction::History { id, context, copy } => {
                let id = id.parse()?;
                let chat = store.shared_snapshot(id)?;
                let text = if context {
                    if chat.request_revision.is_some() {
                        store.request_json(id, chat.status.revision, true)?
                    } else {
                        facet_json::to_string_pretty(&chat.messages)?
                    }
                } else {
                    facet_json::to_string_pretty(chat.as_ref())?
                };
                Ok(Box::new(move |_, ctx| {
                    if copy {
                        ctx.copy_text(text);
                        Ok("Requested clipboard copy".into())
                    } else {
                        Ok(text)
                    }
                }))
            }
            WindowAction::Notebook { request } => {
                let request: NotebookHostRequest = facet_json::from_str(&request)?;
                crate::notebook_host::authorize_remote(&request)?;
                let snapshot = notebooks.snapshot(request.notebook(), None)?;
                let log =
                    cloud_terrastodon_execution::OperationAuthorizationDecisionLog::open_shared(
                        rules.decision_log_path(),
                    )?;
                Ok(Box::new(move |app, ctx| {
                    app.agent_chat.decision_log = Some(log);
                    let reply = app.handle_notebook_host_request(ctx, request, snapshot)?;
                    Ok(facet_json::to_string(&reply)?)
                }))
            }
            WindowAction::Navigate { ref page, .. } => {
                if let Some(route) = page.strip_prefix("notebook/") {
                    notebooks
                        .snapshot(route.split('/').next().unwrap_or_default().parse()?, None)?;
                }
                if let Some(route) = page.strip_prefix("chat/") {
                    ensure!(
                        store.exists(route.split('/').next().unwrap_or_default().parse()?),
                        "Unknown chat"
                    );
                }
                Ok(Box::new(move |app, ctx| app.window_action(ctx, action)))
            }
            _ => {
                bail!("Unexpected background action");
            }
        }
    }

    fn window_action(&mut self, ctx: &Context, action: WindowAction) -> Result<String> {
        let (caller, action) = match action {
            WindowAction::TabDelegated { ticket } => {
                cloud_terrastodon_shell::take_window_tab_grant(&ticket)?
            }
            other => (CallerPrincipal::AnonymousAgent, other),
        };
        match action {
            WindowAction::TabDelegated { .. } => {
                bail!("Nested delegation rejected");
            }
            WindowAction::TabList => Ok(facet_json::to_string(
                &self
                    .tabs
                    .iter()
                    .map(|(_, tab, active)| tab.inspect(active, &caller))
                    .collect::<Vec<_>>(),
            )?),
            WindowAction::TabShow { tab_id }
            | WindowAction::TabPatch { tab_id, .. }
            | WindowAction::TabInvoke { tab_id, .. } => {
                let id = PortalTabId(tab_id);
                let active = self.tabs.active_id() == id;
                let tab = self
                    .tabs
                    .tab_mut(id)
                    .ok_or_else(|| eyre::eyre!("tab closed"))?;
                ensure!(
                    matches!(caller, CallerPrincipal::Human)
                        || matches!(action, WindowAction::TabShow { .. })
                        || !matches!(tab.target(), PortalTabTarget::Page(PortalPage::Favorites)),
                    "Tab action unavailable"
                );
                match action {
                    WindowAction::TabPatch { patch_json, .. } => {
                        let patch: PortalTabUiPatch = facet_json::from_str(&patch_json)?;
                        tab.meta.apply(patch)?;
                    }
                    WindowAction::TabInvoke { action_json, .. } => {
                        let a: SemanticAction = facet_json::from_str(&action_json)?;
                        if let Err(stale) = a.validate(tab.meta.generation, tab.meta.revision) {
                            bail!("{}", facet_json::to_string(&stale)?);
                        }
                        let projection = tab
                            .inspect(active, &caller)
                            .semantics
                            .ok_or_else(|| eyre::eyre!("no semantic tree"))?;
                        let index = projection
                            .nodes
                            .iter()
                            .position(|n| n.id == a.node_id && n.actions.contains(&a.kind))
                            .ok_or_else(|| eyre::eyre!("action unavailable"))?;
                        match a.kind {
                            SemanticActionKind::Scroll => tab.meta.apply(PortalTabUiPatch {
                                scroll_fraction_y: Some(
                                    a.value
                                        .ok_or_else(|| eyre::eyre!("fraction required"))?
                                        .parse()?,
                                ),
                                ..Default::default()
                            })?,
                            SemanticActionKind::Expand | SemanticActionKind::Collapse => {
                                let cell = tab
                                    .meta
                                    .semantics
                                    .as_ref()
                                    .and_then(|t| t.nodes.get(index))
                                    .ok_or_else(|| eyre::eyre!("cell unavailable"))?
                                    .id
                                    .clone();
                                tab.meta
                                    .set_expanded(&cell, a.kind == SemanticActionKind::Expand);
                            }
                            _ => {
                                bail!("unsupported action");
                            }
                        }
                    }
                    _ => {}
                }
                ctx.request_repaint();
                Ok(facet_json::to_string(&tab.inspect(active, &caller))?)
            }
            WindowAction::Ping => Ok(std::process::id().to_string()),
            WindowAction::Navigate { page, current } => {
                let target = if let Some(id) = page.strip_prefix("chat/") {
                    let (id, route) = id.split_once('/').unwrap_or((id, ""));
                    let id = id.parse()?;
                    let view = match route {
                        "" | "conversation" => ChatView::Conversation,
                        "drafts" => ChatView::Drafts,
                        "permissions" => ChatView::Permissions,
                        "settings" => ChatView::Settings,
                        "limits" => ChatView::Limits,
                        "context" => ChatView::History,
                        "context/json" | "context/rich" => {
                            ctx.data_mut(|d| {
                                d.insert_temp(
                                    eframe::egui::Id::new(("context-json", id)),
                                    route == "context/json",
                                )
                            });
                            ChatView::History
                        }
                        _ => {
                            bail!("Unknown chat view {route}");
                        }
                    };
                    PortalTabTarget::Chat { id, view }
                } else if page == "rules/history" {
                    PortalTabTarget::RuleHistory(None)
                } else if let Some(id) = page.strip_prefix("rules/history/") {
                    PortalTabTarget::RuleHistory(Some(id.parse()?))
                } else if page == "mods/add" {
                    PortalTabTarget::ModAdd
                } else if let Some(route) = page.strip_prefix("registry/") {
                    if let Some(name) = route.strip_prefix("type/") {
                        RegistryView::Definition(name.parse()?).target()
                    } else {
                        match route {
                            "types" => RegistryView::Types,
                            "things" => RegistryView::Things,
                            "operations" => RegistryView::Operations,
                            "functions" => RegistryView::Functions,
                            "icons" => RegistryView::Icons,
                            _ => {
                                bail!("Unknown registry view {route}");
                            }
                        }
                        .target()
                    }
                } else if let Some(route) = page.strip_prefix("excalidraw/") {
                    self.canvases.window_route(route)?
                } else if let Some(route) = page.strip_prefix("notebook/") {
                    use crate::notebook_view::NotebookView;
                    let (id, route) = route.split_once('/').unwrap_or((route, ""));
                    let id = id.parse()?;

                    match route {
                        "" | "editor" | "agent-chat" => NotebookView::Editor,
                        "permissions" => NotebookView::Permissions,
                        "history" => NotebookView::History,
                        "variables" => NotebookView::Variables,
                        _ => {
                            bail!("Unknown notebook view {route}");
                        }
                    }
                    .target(id)
                } else {
                    PortalTabTarget::Page(match page.as_str() {
                        "home" => PortalPage::Home,
                        "resource-groups" => PortalPage::ResourceGroups,
                        "subscriptions" => PortalPage::Subscriptions,
                        "resources" => PortalPage::Resources,
                        "shell" | "agent-chat" | "chats" => PortalPage::SHELL_HOME,
                        "examples" => PortalPage::NotebookExamples,
                        "models" => PortalPage::AgentChatModels,
                        "rules" | "profiles" => PortalPage::AgentChatTools,
                        "system-prompt" => PortalPage::AgentChatPrompt,
                        "commands" => PortalPage::ShellCommands,
                        "registry" => PortalPage::Registry,
                        "mods" => PortalPage::Mods,
                        "notebooks" => PortalPage::Notebooks,
                        "excalidraw" => PortalPage::Excalidraw,
                        "theme" => PortalPage::Theme,
                        "chat-theme" => PortalPage::ChatTheme,
                        _ => {
                            bail!("Unknown destination {page}");
                        }
                    })
                };
                if current {
                    self.navigate_current_tab(target);
                } else {
                    let tab = self.open_background_tab(target);
                    ensure!(
                        self.select_tab_for_navigation(tab),
                        "Could not select new tab"
                    );
                }
                Ok(format!("Requested navigation to {page}"))
            }
            WindowAction::Move { x, y } => {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(eframe::egui::pos2(
                    x as f32, y as f32,
                )));
                Ok(format!("Requested position {x}, {y}"))
            }
            WindowAction::UiPreferences { patch_json } => {
                let mut prefs = UiAppearancePreferences::load(ctx);
                if let Some(patch_json) = patch_json {
                    let patch: UiAppearancePatch = facet_json::from_str(&patch_json)?;
                    prefs.apply_patch(patch)?;
                    UiAppearancePreferences::save(ctx, &prefs);
                    prefs.sync_legacy_navigation(ctx);
                }
                Ok(facet_json::to_string_pretty(&prefs)?)
            }
            WindowAction::Chats
            | WindowAction::History { .. }
            | WindowAction::Notebook { .. }
            | WindowAction::Capture { .. }
            | WindowAction::Events { .. } => {
                bail!("Unexpected window action");
            }
        }
    }
}

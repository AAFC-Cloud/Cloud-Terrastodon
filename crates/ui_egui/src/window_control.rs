use crate::app::MyApp;
use crate::chat_view::ChatView;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use crate::window_capture::WindowCapture;
use cloud_terrastodon_shell::NotebookHostRequest;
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

pub(crate) struct WindowControl {
    ctx: Arc<OnceLock<Context>>,
    requests: mpsc::Receiver<WindowRequest>,
}

impl WindowControl {
    pub(crate) fn start() -> Self {
        let (queue, requests) = mpsc::channel(8);
        let ctx = Arc::new(OnceLock::<Context>::new());
        let wake = ctx.clone();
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
        Self { ctx, requests }
    }
}

impl MyApp {
    pub(crate) fn poll_window_control(&mut self, ctx: &Context) {
        self.window_control.ctx.get_or_init(|| ctx.clone());
        self.window_events.observe(&self.tabs);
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

    fn window_action(&mut self, ctx: &Context, action: WindowAction) -> Result<String> {
        match action {
            WindowAction::Notebook { request } => {
                let request: NotebookHostRequest = facet_json::from_str(&request)?;
                let reply = self.handle_notebook_host_request(ctx, request)?;
                Ok(facet_json::to_string(&reply)?)
            }
            WindowAction::Navigate { page, current } => {
                let target = if let Some(id) = page.strip_prefix("chat/") {
                    let (id, route) = id.split_once('/').unwrap_or((id, ""));
                    let id = id.parse()?;
                    ensure!(
                        self.agent_chat.chat_title(id).is_some()
                            || self
                                .agent_chat
                                .approval_store()
                                .chats()
                                .snapshot(id)
                                .is_ok(),
                        "Unknown chat"
                    );
                    let view = match route {
                        "" => ChatView::Conversation,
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
                } else if let Some(route) = page.strip_prefix("notebook/") {
                    use crate::notebook_view::NotebookView;
                    let (id, route) = route.split_once('/').unwrap_or((route, ""));
                    let id = id.parse()?;
                    self.notebooks.store().snapshot(id, None)?;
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
                        "agent-chat" => PortalPage::AgentChat,
                        "mods" => PortalPage::Mods,
                        "notebooks" => PortalPage::Notebooks,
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
            WindowAction::Chats => Ok(self.agent_chat.chat_list()),
            WindowAction::History { id, context, copy } => {
                let text = self.agent_chat.export_chat(
                    id.parse()?,
                    context,
                    self.executor.cancellation(),
                )?;
                if copy {
                    ctx.copy_text(text);
                    Ok("Requested clipboard copy".to_owned())
                } else {
                    Ok(text)
                }
            }
            WindowAction::Ping | WindowAction::Capture { .. } | WindowAction::Events { .. } => {
                bail!("Unexpected window action");
            }
        }
    }
}

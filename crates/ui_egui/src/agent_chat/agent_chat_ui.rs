use super::agent_chat::AgentChat;
use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_composer::attach_dropped_images;
use super::agent_chat_composer::show_composer_panel;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_model_status::show_model_status;
use super::agent_chat_prompt_ui::show_system_prompt;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_rule_reviews::show_rule_reviews;
use super::agent_chat_rule_reviews::show_shell_rule_authoring;
use super::agent_chat_thread::AgentChatThread;
use super::agent_chat_thread_limits::show_thread_limits;
use super::agent_chat_thread_options::show_thread_options;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_transcript::conversation_text;
use super::agent_chat_transcript::show_entry;
use super::agent_chat_transcript::show_message;
use super::agent_chat_transcript::show_system_prompt_bubble;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::agent_chat_transcript_mode::AgentChatTranscriptMode;
use super::estimate_text_tokens::estimate_text_tokens;
use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::chat_view::ChatView;
use crate::format_token_count::format_token_count;
use crate::icons::page_icon;
use crate::inventory_table::show_inventory_table;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use crate::sidebar_expansion_toggle::sidebar_vertical_collapse_toggle;
use crate::sidebar_state::SidebarState;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelCapability;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::AgentChatSettings;
use cloud_terrastodon_shell::AgentChatThreadTitleStore;
use cloud_terrastodon_shell::AgentModelDefaults;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookId;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::ComboBox;
use eframe::egui::DragValue;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Image;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Panel;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use egui_extras::Column;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;
use teamy_tracing::gui::DiagnosticReportView;

pub(crate) fn show_paired_agent_chat_pane(
    app: &mut MyApp,
    ui: &mut Ui,
    notebook_id: NotebookId,
    notebook_title: &str,
    agent_profile_id: &CommandProfileId,
) {
    show_chat_pane(
        app,
        ui,
        Some((notebook_id, notebook_title, agent_profile_id)),
    );
}

fn show_chat_pane(
    app: &mut MyApp,
    ui: &mut Ui,
    pairing: Option<(NotebookId, &str, &CommandProfileId)>,
) {
    let notebook_id = pairing.map(|(id, _, _)| id);
    if app.agent_chat.rules.is_none() && app.agent_chat.rules_error.is_none() {
        app.agent_chat.reload_approvals();
    }
    if !app.agent_chat.models.was_requested() {
        app.load_agent_chat_models(ui.ctx(), AgentChatModelLoad::Initial);
    }
    let dropped_images = AgentChatAttachment::take_dropped_images(ui.ctx(), ui.max_rect());
    let tab = app.tabs.active_id();
    let picker_id = ui.make_persistent_id(("agent-model-picker", tab, notebook_id));
    let mut picking_model = ui.data(|data| data.get_temp::<bool>(picker_id).unwrap_or(false));

    let thread_indices: Vec<usize> = app
        .agent_chat
        .threads
        .iter()
        .enumerate()
        .filter_map(|(idx, thread)| (thread.notebook_id == notebook_id).then_some(idx))
        .collect();
    let selected_index = app
        .agent_chat
        .selected
        .get(&tab)
        .copied()
        .filter(|idx| thread_indices.contains(idx))
        .or_else(|| thread_indices.first().copied())
        .or_else(|| {
            if picking_model {
                None
            } else {
                let (id, title, profile) = pairing?;
                app.agent_chat.ensure_paired_thread(id, title, profile)
            }
        });
    if let Some(index) = selected_index {
        app.agent_chat.selected.insert(tab, index);
        if let Some((_, _, profile)) = pairing
            && let Some(thread) = app.agent_chat.threads.get_mut(index)
        {
            thread.profile_id = profile.clone();
        }
    }

    ui.horizontal_wrapped(|ui| {
        if !thread_indices.is_empty()
            && let Some(active) = selected_index
        {
            let active_title = app
                .agent_chat
                .threads
                .get(active)
                .map_or("Thread", |thread| thread.title.as_str());
            ComboBox::from_id_salt(("paired-agent-thread-select", notebook_id))
                .selected_text(active_title)
                .show_ui(ui, |ui| {
                    for &idx in &thread_indices {
                        if let Some(thread) = app.agent_chat.threads.get(idx) {
                            let label = if thread.needs_review() {
                                format!("{} (approval)", thread.title)
                            } else {
                                thread.title.clone()
                            };
                            if ui.selectable_label(idx == active, label).clicked() {
                                app.agent_chat.selected.insert(tab, idx);
                                picking_model = false;
                            }
                        }
                    }
                });
        }
        if let Some(index) = selected_index {
            let model_maximum_context = app
                .agent_chat
                .threads
                .get(index)
                .and_then(|thread| app.agent_chat.models.model_maximum_context(&thread.model));
            let rules = app.agent_chat.rules.as_ref();
            if let Some(thread) = app.agent_chat.threads.get_mut(index) {
                ui.checkbox(&mut thread.show_turn_meter, "Turn meter")
                    .on_hover_text(
                        "Append a concise [turn | context | elapsed] line to tool outputs",
                    );
                show_thread_options(ui, thread);
                show_thread_limits(ui, thread, rules, model_maximum_context);
                show_thread_copy_menu(ui, thread, rules, app.executor.cancellation());
            }
        }
        if selected_index.is_some()
            && ui
                .add(
                    Button::new(if picking_model {
                        "Back to chat"
                    } else if pairing.is_some() {
                        "Switch model"
                    } else {
                        "+ New chat"
                    })
                    .frame_when_inactive(false),
                )
                .clicked()
        {
            picking_model = !picking_model;
        }
    });
    ui.separator();

    if picking_model || selected_index.is_none() {
        let mut pending_images = dropped_images;
        if let Some(mut thread) = show_chat_model_picker(ui, app, pairing, &mut pending_images) {
            attach_dropped_images(ui, &mut thread, pending_images);
            let index = app.agent_chat.threads.len();
            app.agent_chat.threads.push(thread);
            app.agent_chat.selected.insert(tab, index);
            picking_model = false;
            ui.ctx().request_repaint();
        }
        ui.data_mut(|data| data.insert_temp(picker_id, picking_model));
        return;
    }
    ui.data_mut(|data| data.insert_temp(picker_id, picking_model));

    let Some(index) = selected_index else {
        return;
    };

    if !dropped_images.is_empty()
        && let Some(thread) = app.agent_chat.threads.get_mut(index)
    {
        attach_dropped_images(ui, thread, dropped_images);
    }

    if let Some(thread) = app.agent_chat.threads.get(index) {
        show_thread_status(ui, thread, app.agent_chat.rules.as_ref());
        ui.add_space(4.0);
    }

    show_chat_conversation(app, ui, index, notebook_id);
}

fn show_chat_conversation(
    app: &mut MyApp,
    ui: &mut Ui,
    index: usize,
    notebook_id: Option<NotebookId>,
) {
    let mut navigation = None;
    let refinement = ui
        .push_id(("paired-agent-chat-thread", notebook_id, index), |ui| {
            show_thread(app, ui, index, &mut navigation)
        })
        .inner;
    if let Some(refinement) = refinement {
        app.open_agent_chat_rule_refinement(index, refinement, ui.ctx());
    }
    if let Some(open) = navigation {
        open.apply(app);
    }
}

fn show_chat_resource(app: &mut MyApp, ui: &mut Ui, target: PortalTabTarget) {
    let mut open = None;
    match target {
        PortalTabTarget::ChatCreate => {
            let mut images = AgentChatAttachment::take_dropped_images(ui.ctx(), ui.max_rect());
            if let Some(mut thread) = show_chat_model_picker(ui, app, None, &mut images) {
                attach_dropped_images(ui, &mut thread, images);
                thread.model_maximum = app.agent_chat.models.model_maximum_context(&thread.model);
                let rules = app.agent_chat.approval_store();
                let store = rules.chats();
                let created = rules.prompt_store().load().and_then(|prompt| {
                    store.create(
                        thread.model.name.clone(),
                        thread.title,
                        prompt,
                        cloud_terrastodon_execution::ExecutionOrigin::User,
                    )
                });
                match created {
                    Ok(status) => {
                        if !thread.attachments.is_empty() {
                            use cloud_terrastodon_execution::ExecutionOrigin::User;
                            use cloud_terrastodon_ollama_types::{
                                OllamaMessage, OllamaMessageRole,
                            };
                            use cloud_terrastodon_shell::agent_chat::*;
                            let mut message = OllamaMessage::new(OllamaMessageRole::User, "");
                            message.images =
                                thread.attachments.into_iter().map(|a| a.image).collect();
                            if let Err(e) = store.append(
                                status.chat_id,
                                None,
                                User,
                                ChatChange::Edit(ChatEdit::DraftCreated(ChatDraft::new(
                                    User, message,
                                ))),
                            ) {
                                ui.label(format!("{e:#}"));
                            }
                        }
                        open = Some(PortalTabTarget::Chat {
                            id: status.chat_id,
                            view: ChatView::Conversation,
                        });
                    }
                    Err(e) => {
                        ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                    }
                }
            }
        }
        PortalTabTarget::Chat { id, view } => {
            let Some(index) = app
                .agent_chat
                .threads
                .iter()
                .position(|t| t.id() == id && t.notebook_id.is_none())
            else {
                if let Err(e) = super::durable_chat::show(app, ui, id, view) {
                    ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                }
                return;
            };
            app.agent_chat.selected.insert(app.tabs.active_id(), index);
            let rules = app.agent_chat.rules.as_ref();
            let thread = &mut app.agent_chat.threads[index];
            if view != ChatView::Conversation {
                ui.heading(view.label());
                ui.add_space(8.0);
            }
            match view {
                ChatView::Drafts => {
                    ui.label(&thread.draft);
                }
                ChatView::Conversation => {
                    let images = AgentChatAttachment::take_dropped_images(ui.ctx(), ui.max_rect());
                    if !images.is_empty() {
                        attach_dropped_images(ui, thread, images);
                    }
                    show_chat_conversation(app, ui, index, None);
                }
                ChatView::Limits => {
                    super::agent_chat_thread_limits::show_limits(
                        ui,
                        thread,
                        rules,
                        thread.model_maximum,
                    );
                }
                ChatView::Settings => {
                    ui.checkbox(
                        &mut thread.show_turn_meter,
                        "Include turn, context and elapsed time in tool responses",
                    );
                    ui.weak("The agent can request edits to working context through tool-result commands. The conversation retains the original tool calls and results.");
                    ui.separator();
                    ui.strong("Chat title");
                    let pending = thread.pending_title.is_some();
                    if ui
                        .add_enabled(
                            !pending && thread.turn.is_none() && thread.history().is_some(),
                            Button::new(if pending {
                                "Generating title…"
                            } else {
                                "Recompute title"
                            }),
                        )
                        .clicked()
                    {
                        thread.request_title(&app.executor, &app.work_tracker, ui.ctx(), rules);
                    }
                    ui.weak("Uses a separate request to this model with recent messages. You can also rename the chat in Chat options.");
                    if let Some(error) = &thread.title_error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                }
                ChatView::Permissions => {
                    ui.strong("Command profile");
                    let profile = thread.resolved_profile();
                    ui.weak(&profile.description);
                    super::agent_chat_composer::show_profile(ui, thread);
                    ui.separator();
                    ui.strong("Temporary read access");
                    ui.weak("Under Command defaults, allow built-in commands whose entire action tree only reads. Saved denials, explicit prompts and output sharing limits still apply.");
                    let now = jiff::Timestamp::now();
                    if thread.profile_id == CommandProfileId::manual() {
                        if let Some(end) = thread.reads_until.filter(|&end| end > now) {
                            ui.label(format!("Reads permitted until {end}"));
                            if ui
                                .add_enabled(
                                    thread.turn.is_none(),
                                    Button::new("Revoke read access"),
                                )
                                .clicked()
                            {
                                thread.reads_until = None;
                            }
                        } else if ui
                            .add_enabled(
                                thread.turn.is_none(),
                                Button::new("Permit reads for 15 minutes"),
                            )
                            .clicked()
                        {
                            thread.reads_until = Some(now + std::time::Duration::from_secs(900));
                        }
                    } else if profile.read_only_subspaces_permitted {
                        ui.label("This profile already permits reads. Choose Command defaults for temporary access.");
                    } else {
                        ui.label("Choose Command defaults to enable temporary reads.");
                    }
                    ui.separator();
                    super::agent_chat_composer::show_active_permits(ui, thread, true);
                    if ui.button("All rules and profiles").clicked() {
                        open = Some(PortalTabTarget::Page(PortalPage::AgentChatTools));
                    }
                }
                ChatView::History => {
                    use super::agent_chat_result_preview_format::AgentChatResultPreviewFormat as Preview;
                    use cloud_terrastodon_app::{CliOutput, OutputFormat};
                    let Some(history) = thread.history() else {
                        ui.weak("Send a message to see the Ollama conversation here.");
                        return;
                    };
                    ui.weak("Inspect the messages, tools and settings in the model context. The conversation keeps local results even when they are shortened or removed here.");
                    let picker = ui.make_persistent_id(("chat-history", id));
                    let mut format = ui.data(|d| {
                        d.get_temp::<Preview>(picker)
                            .unwrap_or(Preview::Output(OutputFormat::Json))
                    });
                    ui.horizontal(|ui| {
                        for choice in [
                            Preview::Output(OutputFormat::Json),
                            Preview::Output(OutputFormat::FacetPretty),
                            Preview::Tree,
                            Preview::Table,
                        ] {
                            ui.selectable_value(&mut format, choice, choice.label());
                        }
                        if ui.button("Copy JSON").clicked()
                            && let Ok(json) = thread.raw_ollama_json(rules, true)
                        {
                            ui.ctx().copy_text(json);
                        }
                    });
                    ui.data_mut(|d| d.insert_temp(picker, format));
                    let mut navigation = None;
                    let preview = picker.with(thread.history_revision);
                    super::agent_chat_tool_result::AgentChatToolResult::show_cli_output_in_format(
                        ui,
                        &CliOutput::facet(history.clone()),
                        preview,
                        format,
                        None,
                        app.executor.cancellation(),
                        true,
                        &mut navigation,
                    );
                    if let Some(nav) = navigation {
                        nav.apply(app);
                    }
                }
            }
        }
        _ => {
            ui.horizontal(|ui| {
                ui.heading("Chats");
                if ui.button("+ Create chat").clicked() {
                    open = Some(PortalTabTarget::ChatCreate);
                }
            });
            let stored = super::durable_chat::inventory(app, ui).unwrap_or_else(|e| {
                ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                0
            });
            let threads = app
                .agent_chat
                .threads
                .iter()
                .filter(|thread| thread.notebook_id.is_none())
                .rev()
                .collect::<Vec<_>>();
            if threads.is_empty() && stored == 0 {
                ui.weak("Create a chat to start a conversation in this session.");
            } else if !threads.is_empty() {
                if let Some(destination) = show_chat_table(ui, &threads) {
                    destination.apply(app);
                }
            }
        }
    }
    if let Some(target) = open {
        app.navigate_current_tab(target);
    }
}

pub(super) fn show_chat_table(ui: &mut Ui, threads: &[&AgentChatThread]) -> Option<PortalTabOpen> {
    // The entire row is a navigation target. Selectable labels intercept pointer presses.
    ui.scope(|ui| {
        ui.style_mut().interaction.selectable_labels = false;
        let mut destination = None;
        show_inventory_table(ui, |table| {
            table
                .id_salt("standalone-chats")
                .sense(eframe::egui::Sense::click())
                .column(Column::initial(300.0).clip(true))
                .column(Column::initial(180.0).clip(true))
                .column(Column::initial(64.0))
                .column(Column::remainder())
                .header(28.0, |mut header| {
                    for name in ["Title", "Model", "Turns", "Status"] {
                        header.col(|ui| {
                            ui.strong(name);
                        });
                    }
                })
                .body(|body| {
                    body.rows(30.0, threads.len(), |mut row| {
                        let thread = threads[row.index()];
                        row.col(|ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(&thread.title)
                                        .color(ui.visuals().hyperlink_color),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&thread.title);
                        });
                        row.col(|ui| {
                            ui.label(thread.model.name.as_str());
                        });
                        row.col(|ui| {
                            ui.label(thread.turn_count.to_string());
                        });
                        row.col(|ui| {
                            ui.label(if thread.needs_review() {
                                "Approval needed"
                            } else if thread.turn.is_some() {
                                "Running"
                            } else {
                                "Idle"
                            });
                        });
                        let response = row
                            .response()
                            .on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
                        destination = PortalTabOpen::from_navigation_response(&response, || {
                            PortalTabTarget::Chat {
                                id: thread.id(),
                                view: ChatView::Conversation,
                            }
                        })
                        .or(destination.take());
                    })
                });
        });

        destination
    })
    .inner
}

pub(crate) fn show_agent_chat(app: &mut MyApp, ui: &mut Ui, target: PortalTabTarget) {
    let page = target.page();
    if app.agent_chat.rules.is_none() && app.agent_chat.rules_error.is_none() {
        app.agent_chat.reload_approvals();
    }
    let awaiting_review = app.agent_chat.awaiting_rule_review_count();
    let active = match &target {
        PortalTabTarget::Chat { id, .. } => app
            .agent_chat
            .threads
            .iter_mut()
            .find(|t| t.id() == *id && t.notebook_id.is_none()),
        _ => None,
    };
    let maximum = active.as_ref().and_then(|thread| thread.model_maximum);
    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    show_agent_chat_header_bar(
        ui,
        sidebar,
        active,
        app.agent_chat.rules.as_ref(),
        maximum,
        app.executor.cancellation(),
    );
    let destination = show_agent_chat_navigation(ui, page, &mut sidebar, awaiting_review, &target);
    app.tabs.set_pane_resource_navigation(pane, sidebar);
    match destination {
        Some(PortalTabOpen::Current(target)) => {
            app.navigate_current_tab(target);
            return;
        }
        Some(PortalTabOpen::Background(
            target @ PortalTabTarget::Page(PortalPage::AgentChatPrompt),
        )) => {
            let thread = app.agent_chat.selected.get(&app.tabs.active_id()).copied();
            app.open_background_tab_with(target, move |app, tab| {
                if let Some(thread) = thread {
                    app.agent_chat.selected.insert(tab, thread);
                }
            });
        }
        Some(open) => {
            if open.apply(app) {
                return;
            }
        }
        None => {}
    }

    if (page == PortalPage::AgentChatModels
        || matches!(
            target,
            PortalTabTarget::ChatCreate | PortalTabTarget::Chat { .. }
        ))
        && !app.agent_chat.models.was_requested()
    {
        app.load_agent_chat_models(ui.ctx(), AgentChatModelLoad::Initial);
    }

    if let Err(error) = app.agent_chat.models.load_contexts(
        &app.executor,
        &app.work_cache,
        &app.work_tracker,
        ui.ctx(),
    ) {
        tracing::debug!(%error, "Could not start reading Ollama model context metadata");
    }
    match page {
        PortalPage::AgentChat => {
            CentralPanel::default()
                .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 8)))
                .show(ui, |ui| {
                    let resource = match &target {
                        PortalTabTarget::Chat { id, view } => (Some(*id), view.label()),
                        PortalTabTarget::ChatCreate => (None, "create"),
                        _ => (None, "chats"),
                    };
                    ui.push_id(resource, |ui| show_chat_resource(app, ui, target))
                        .inner
                });
        }
        PortalPage::AgentChatModels => {
            CentralPanel::default()
                .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
                .show(ui, |ui| show_models(ui, app))
                .inner
        }
        PortalPage::AgentChatTools => {
            CentralPanel::default()
                .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
                .show(ui, |ui| show_tools(ui, &mut app.agent_chat))
                .inner
        }
        PortalPage::AgentChatPrompt => {
            CentralPanel::default()
                .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
                .show(ui, |ui| {
                    show_system_prompt(ui, &mut app.agent_chat, app.tabs.active_id())
                })
                .inner
        }
        _ => {}
    }
}

fn chat_navigation_width(expanded: bool) -> f32 {
    if expanded { 188.0 } else { 44.0 }
}

pub(super) fn show_agent_chat_navigation(
    ui: &mut Ui,
    page: PortalPage,
    sidebar: &mut SidebarState,
    awaiting_review: usize,
    target: &PortalTabTarget,
) -> Option<PortalTabOpen> {
    if sidebar.collapsed_vertically {
        return None;
    }
    let show_labels = sidebar.expanded;
    let tools = if awaiting_review == 0 {
        "Rules & Profiles".to_owned()
    } else {
        format!("Rules ({awaiting_review})")
    };
    Panel::left(ui.make_persistent_id("agent-chat-navigation"))
        .exact_size(chat_navigation_width(show_labels))
        .resizable(false)
        .frame(Frame::NONE)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            sidebar_expansion_toggle(ui, &mut sidebar.expanded, "Agent Chat navigation");
            sidebar_vertical_collapse_toggle(
                ui,
                &mut sidebar.collapsed_vertically,
                "Agent Chat navigation",
            );
            if let PortalTabTarget::Chat { id, view } = target {
                let mut open = navigation_tile(
                    ui,
                    "All chats",
                    page_icon(PortalPage::AgentChat),
                    false,
                    show_labels,
                    || PortalTabTarget::Page(PortalPage::AgentChat),
                );
                ui.separator();
                for (tab, icon) in [
                    (ChatView::Conversation, PortalPage::AgentChat),
                    (ChatView::Drafts, PortalPage::AgentChatPrompt),
                    (ChatView::History, PortalPage::History),
                    (ChatView::Permissions, PortalPage::AgentChatTools),
                    (ChatView::Settings, PortalPage::AgentChatPrompt),
                    (ChatView::Limits, PortalPage::AgentChatModels),
                ] {
                    open = navigation_tile(
                        ui,
                        tab.label(),
                        page_icon(icon),
                        *view == tab,
                        show_labels,
                        || PortalTabTarget::Chat { id: *id, view: tab },
                    )
                    .or(open);
                }
                ui.separator();
                return navigation_tile(
                    ui,
                    "New chat",
                    page_icon(PortalPage::AgentChat),
                    false,
                    show_labels,
                    || PortalTabTarget::ChatCreate,
                )
                .or(open);
            }
            [
                (PortalPage::AgentChat, "Chats"),
                (PortalPage::AgentChatModels, "Models"),
                (PortalPage::AgentChatTools, tools.as_str()),
                (PortalPage::AgentChatPrompt, "System prompt"),
                (PortalPage::ShellCommands, "Commands"),
            ]
            .into_iter()
            .filter_map(|(section, label)| {
                navigation_tile(
                    ui,
                    label,
                    page_icon(section),
                    page == section && !matches!(target, PortalTabTarget::ChatCreate),
                    show_labels,
                    || PortalTabTarget::Page(section),
                )
            })
            .last()
        })
        .inner
}

fn show_chat_model_picker(
    ui: &mut Ui,
    app: &mut MyApp,
    pairing: Option<(NotebookId, &str, &CommandProfileId)>,
    pending_images: &mut Vec<PathBuf>,
) -> Option<AgentChatThread> {
    let notebook_id = pairing.map(|(id, _, _)| id);
    ui.strong(if pairing.is_some() {
        "Choose a model for this Notebook's Agent Chat"
    } else {
        "Choose a model to start a new chat"
    });
    let error_id = ui.make_persistent_id(("create-paired-thread-error", notebook_id));
    if let Some(error) = ui.data(|data| data.get_temp::<String>(error_id)) {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    show_model_status(ui, app);
    let prompt_store = app.agent_chat.approval_store().prompt_store();
    let decision_log = app.agent_chat.decision_log();
    let catalogue = &app.agent_chat.models;
    let server = catalogue.server.as_ref()?;
    if !pending_images.is_empty() {
        ui.horizontal_wrapped(|ui| {
            let count = pending_images.len();
            let images = if count == 1 { "image" } else { "images" };
            ui.label(format!("Choose a vision model to attach {count} {images}."));
            if ui
                .add(Button::new("Clear").frame_when_inactive(false))
                .clicked()
            {
                pending_images.clear();
            }
        });
    }
    if catalogue.models.is_empty() {
        return None;
    }
    ui.add_space(6.0);
    ScrollArea::vertical()
        .id_salt(("paired-model-cards", notebook_id))
        .show(ui, |ui| {
            let gap = 8.0;
            let width = ui.available_width();
            let columns = ((width + gap) / (180.0 + gap)).floor().clamp(1.0, 3.0) as usize;
            let card_width = ((width + gap) / columns as f32 - gap).min(280.0);
            Grid::new(("paired-model-grid", notebook_id))
                .num_columns(columns)
                .spacing([gap, gap])
                .show(ui, |ui| {
                    let mut selected = None;
                    for (index, model) in catalogue.models.iter().enumerate() {
                        if show_model_card(ui, model, card_width, !pending_images.is_empty()) {
                            let created = if let Some((id, title, profile)) = pairing {
                                AgentChatThread::new_paired_for_notebook(
                                    id,
                                    title.to_owned(),
                                    profile.clone(),
                                    server.clone(),
                                    model.clone(),
                                    catalogue.loaded_context_length(&model.name),
                                    &prompt_store,
                                    decision_log.clone(),
                                )
                            } else {
                                AgentChatThread::new_in_store_with_log(
                                    server.clone(),
                                    model.clone(),
                                    catalogue.loaded_context_length(&model.name),
                                    &AgentChatThreadTitleStore::app_home(),
                                    &prompt_store,
                                    decision_log.clone(),
                                )
                            };
                            match created {
                                Ok(mut thread) => {
                                    if pairing.is_none() {
                                        thread.title = format!(
                                            "Chat {} · {}",
                                            app.agent_chat.threads.len() + 1,
                                            model.name
                                        );
                                    }
                                    ui.data_mut(|data| data.remove::<String>(error_id));
                                    selected = Some(thread);
                                }
                                Err(error) => {
                                    let error = capture_gui_failure(
                                        error,
                                        "Could not create Agent Chat thread",
                                    );
                                    ui.data_mut(|data| {
                                        data.insert_temp(error_id, format!("{:#}", error.report));
                                    });
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                        if (index + 1) % columns == 0 {
                            ui.end_row();
                        }
                    }
                    selected
                })
                .inner
        })
        .inner
}

fn show_model_card(ui: &mut Ui, model: &OllamaModel, width: f32, needs_vision: bool) -> bool {
    let unavailable = if model.remote_model.is_some() || model.remote_host.is_some() {
        Some("Remote model")
    } else if !model.capabilities.is_empty()
        && !model
            .capabilities
            .contains(&OllamaModelCapability::Completion)
    {
        Some("Chat unavailable")
    } else if needs_vision
        && !model.capabilities.is_empty()
        && !model.capabilities.contains(&OllamaModelCapability::Vision)
    {
        Some("Image input unavailable")
    } else {
        None
    };
    let info = unavailable.map_or_else(|| capabilities(model), str::to_owned);
    let mut text = LayoutJob::default();
    text.wrap.max_width = (width - 24.0).max(1.0);
    text.append(
        model.name.as_str(),
        0.0,
        TextFormat::simple(FontId::proportional(16.0), ui.visuals().text_color()),
    );
    text.append(
        &format!("\n{info}\n{:.1} GiB", model.size as f64 / 1_073_741_824.0),
        0.0,
        TextFormat::simple(FontId::proportional(12.0), ui.visuals().weak_text_color()),
    );
    let card = Button::new(text)
        .min_size(Vec2::new(width, 82.0))
        .corner_radius(8)
        .stroke(ui.visuals().widgets.inactive.bg_stroke);
    ui.add_enabled(unavailable.is_none(), card)
        .on_hover_text(model.name.as_str())
        .clicked()
}

fn show_thread(
    app: &mut MyApp,
    ui: &mut Ui,
    index: usize,
    navigation: &mut Option<PortalTabOpen>,
) -> Option<AgentChatRuleRefinement> {
    const SCROLLBAR_GUTTER: Margin = Margin {
        right: 16,
        ..Margin::ZERO
    };

    let palette = AgentChatBubblePalette::for_visuals(ui.visuals());
    let rules = app.agent_chat.rules.as_ref();
    let system_prompt = app
        .agent_chat
        .threads
        .get(index)?
        .system_prompt_preview(rules);
    let thread = app.agent_chat.threads.get_mut(index)?;
    if thread.selection_mode {
        let selected_count = thread.selected_entries.len();
        Frame::NONE
            .fill(ui.visuals().faint_bg_color)
            .corner_radius(6)
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if selected_count == 0 {
                        ui.weak("Select messages to copy · Shift+click to select a range");
                    } else {
                        let noun = if selected_count == 1 {
                            "message"
                        } else {
                            "messages"
                        };
                        ui.strong(format!("{selected_count} {noun} selected"));
                    }
                    let copy_selected_mode = ui
                        .add_enabled_ui(selected_count > 0, |ui| {
                            ui.menu_button("Copy selected", |ui| {
                                let mode = show_transcript_copy_modes(ui);
                                if mode.is_some() {
                                    ui.close();
                                }
                                mode
                            })
                            .inner
                            .flatten()
                        })
                        .inner;
                    if let Some(mode) = copy_selected_mode {
                        match conversation_text(
                            thread,
                            mode,
                            Some(&thread.selected_entries),
                            app.executor.cancellation(),
                        ) {
                            Ok(text) => ui.ctx().copy_text(text),
                            Err(error) => thread.record_error(capture_gui_failure(
                                error,
                                "Could not copy selected Agent Chat messages",
                            )),
                        }
                    }
                    if ui
                        .add_enabled(
                            !thread.entries.is_empty(),
                            Button::new("Select all").frame_when_inactive(false),
                        )
                        .clicked()
                    {
                        thread.select_all_entries();
                    }
                    if ui
                        .add_enabled(
                            selected_count > 0,
                            Button::new("Clear").frame_when_inactive(false),
                        )
                        .clicked()
                    {
                        thread.clear_selection();
                    }
                    if ui
                        .add(Button::new("Done").frame_when_inactive(false))
                        .clicked()
                    {
                        thread.set_selection_mode(false);
                    }
                });
            });
        ui.add_space(6.0);
    }

    let mut composer_refinement = None;
    let send = show_composer_panel(
        ui,
        thread,
        app.executor.cancellation(),
        navigation,
        &mut composer_refinement,
        SCROLLBAR_GUTTER,
    );
    if send {
        thread.start_from_ui(
            &app.executor,
            app.account_authentication_updates.subscribe(),
            &app.work_cache,
            &app.work_tracker,
            app.log_toast_cursor,
            ui.ctx(),
        );
    }

    let mut promotions = Vec::new();
    let transcript_refinement = ScrollArea::vertical()
        .id_salt("agent-chat-transcript")
        .content_margin(SCROLLBAR_GUTTER)
        .stick_to_bottom(true)
        .min_scrolled_height(0.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.push_id("system-prompt", |ui| {
                show_system_prompt_bubble(ui, &system_prompt, &palette);
            });
            ui.add_space(12.0);
            let mut refinement = None;
            let selection_mode = thread.selection_mode;
            for entry_index in 0..thread.entries.len() {
                let mut toggle_selection = None;
                let selected = selection_mode && thread.selected_entries.contains(&entry_index);
                let (before, rest) = thread.entries.split_at_mut(entry_index);
                let Some((entry, after)) = rest.split_first_mut() else {
                    break;
                };
                let clicked = ui
                    .push_id(entry_index, |ui| {
                        if selection_mode {
                            ui.horizontal_top(|ui| {
                                let mut checked = selected;
                                let checkbox = ui.checkbox(&mut checked, "").on_hover_text(
                                    "Select message to copy (Shift+click for range)",
                                );
                                if checkbox.clicked() {
                                    let shift_held = ui.input(|input| input.modifiers.shift);
                                    toggle_selection = Some((entry_index, shift_held));
                                }
                                ui.allocate_ui_with_layout(
                                    Vec2::new(ui.available_width().max(1.0), 0.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        show_entry(
                                            ui,
                                            before,
                                            entry,
                                            after,
                                            &palette,
                                            app.executor.cancellation(),
                                            navigation,
                                        )
                                    },
                                )
                                .inner
                            })
                            .inner
                        } else {
                            show_entry(
                                ui,
                                before,
                                entry,
                                after,
                                &palette,
                                app.executor.cancellation(),
                                navigation,
                            )
                        }
                    })
                    .inner;
                if let Some((index, shift_held)) = toggle_selection {
                    thread.toggle_entry_selection(index, shift_held);
                }
                match clicked {
                    Some(AgentChatTranscriptAction::Refine(request)) => {
                        refinement = refinement.or(Some(request));
                    }
                    Some(AgentChatTranscriptAction::Promote {
                        stage_index,
                        permission,
                    }) => {
                        promotions.push((entry_index, stage_index, permission));
                    }
                    None => {}
                }
                ui.add_space(12.0);
            }
            if !thread.preview.is_empty() {
                let preview_tokens = estimate_text_tokens(&thread.preview);
                let preview_rate = thread.preview_started_at.and_then(|started| {
                    AgentChatTokenRate::from_estimated(preview_tokens, started.elapsed())
                });
                ui.push_id(thread.entries.len(), |ui| {
                    show_message(
                        ui,
                        "Assistant",
                        &thread.preview,
                        &[],
                        Some(preview_tokens),
                        preview_rate,
                        &palette,
                        true,
                    );
                });
            }
            refinement
        })
        .inner;
    let demo_account = app.executor.account_scope().map(|scope| scope.account_id());
    let mut rules_changed = false;
    for (entry_index, stage_index, permission) in promotions {
        match thread.apply_post_run_promotion(demo_account, &permission) {
            Ok(saved_rule) => {
                rules_changed |= saved_rule;
                if let Some(review) = thread
                    .entries
                    .get_mut(entry_index)
                    .and_then(|entry| entry.pipeline_review.as_mut())
                {
                    review.apply_stage_promotion(stage_index, permission);
                }
            }
            Err(error) => {
                if let Some(review) = thread
                    .entries
                    .get_mut(entry_index)
                    .and_then(|entry| entry.pipeline_review.as_mut())
                {
                    review.record_stage_error(
                        stage_index,
                        capture_gui_failure(error, "Could not save authorization"),
                    );
                }
            }
        }
    }
    if rules_changed {
        app.agent_chat.reload_approvals();
    }
    composer_refinement.or(transcript_refinement)
}

pub(super) fn show_agent_chat_header_bar(
    ui: &mut Ui,
    sidebar: SidebarState,
    thread: Option<&mut AgentChatThread>,
    rules: Option<&AgentApprovalPolicy>,
    model_maximum_context: Option<u64>,
    scope: &CancellationScope,
) {
    const HEADER_ROW_HEIGHT: f32 = 38.0;

    let expanded = sidebar.expanded || sidebar.collapsed_vertically || thread.is_none();
    Frame::NONE
        .inner_margin(Margin {
            right: 12,
            top: 4,
            bottom: 4,
            ..Margin::ZERO
        })
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), HEADER_ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let title = |ui: &mut Ui| {
                        ui.label(RichText::new("Agent Chat").strong().size(22.0));
                    };
                    Panel::left(ui.make_persistent_id("chat-brand"))
                        .exact_size(chat_navigation_width(expanded))
                        .resizable(false)
                        .show_separator_line(thread.is_some())
                        .frame(Frame::NONE)
                        .show(ui, |ui| {
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add_space(if expanded { 12.0 } else { 7.0 });
                                ui.add(
                                    Image::new(page_icon(PortalPage::AgentChat))
                                        .fit_to_exact_size(Vec2::splat(30.0)),
                                );
                                if expanded {
                                    title(ui);
                                }
                            });
                        });
                    if let Some(thread) = thread {
                        ui.add_space(12.0);
                        if !expanded {
                            title(ui);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            show_thread_copy_menu(ui, thread, rules, scope);
                            show_thread_limits(ui, thread, rules, model_maximum_context);
                            show_thread_options(ui, thread);
                            let remaining_width = ui.available_width().max(80.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(remaining_width, HEADER_ROW_HEIGHT),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_max_width(remaining_width);
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.add(
                                        Label::new(
                                            RichText::new(&thread.title).strong().size(15.0),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&thread.title);
                                    show_thread_status(ui, thread, rules);
                                },
                            );
                        });
                    }
                },
            );
        });
}

fn show_thread_copy_menu(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    rules: Option<&AgentApprovalPolicy>,
    scope: &CancellationScope,
) {
    let has_messages = !thread.entries.is_empty() || !thread.preview.is_empty();
    let mut copy_mode = None;
    let mut copy_raw_json = None;
    ui.menu_button("Copy conversation", |ui| {
        ui.add_enabled_ui(has_messages, |ui| {
            copy_mode = show_transcript_copy_modes(ui);
        });
        ui.separator();
        if ui
            .button("Copy raw Ollama JSON (messages)")
            .on_hover_text("Copies the latest /api/chat request JSON without tool definitions")
            .clicked()
        {
            copy_raw_json = Some(false);
        }
        if ui
            .button("Copy raw Ollama JSON (full request)")
            .on_hover_text("Copies the latest /api/chat request JSON including advertised tools")
            .clicked()
        {
            copy_raw_json = Some(true);
        }
        if copy_mode.is_some() || copy_raw_json.is_some() {
            ui.close();
        }
    });
    if let Some(mode) = copy_mode {
        match conversation_text(thread, mode, None, scope) {
            Ok(text) => ui.ctx().copy_text(text),
            Err(error) => thread.record_error(capture_gui_failure(
                error,
                "Could not copy Agent Chat conversation",
            )),
        }
    }
    if let Some(include_tools) = copy_raw_json {
        match thread.raw_ollama_json(rules, include_tools) {
            Ok(json) => ui.ctx().copy_text(json),
            Err(error) => thread.record_error(capture_gui_failure(
                error,
                "Could not copy raw Ollama conversation JSON",
            )),
        }
    }
}

fn show_transcript_copy_modes(ui: &mut Ui) -> Option<AgentChatTranscriptMode> {
    [
        (
            "Copy with model-sent tool text",
            "Includes the exact tool text sent to Ollama and omits local-only notices",
            AgentChatTranscriptMode::ModelSent,
        ),
        (
            "Copy with tool results",
            "Includes private and oversized results as JSON",
            AgentChatTranscriptMode::Results,
        ),
        (
            "Copy with result shapes",
            "Includes field names and types",
            AgentChatTranscriptMode::Shapes,
        ),
        (
            "Copy with result summaries",
            "Includes tool result numbers and status",
            AgentChatTranscriptMode::Summaries,
        ),
    ]
    .into_iter()
    .find_map(|(label, tooltip, mode)| {
        ui.button(label)
            .on_hover_text(tooltip)
            .clicked()
            .then_some(mode)
    })
}

fn show_thread_status(ui: &mut Ui, thread: &AgentChatThread, policy: Option<&AgentApprovalPolicy>) {
    let usage = thread.context_usage(policy);
    let mut status = format!("{} · {}", thread.model.name, capabilities(&thread.model));
    let mut detail = match (usage.last_used_tokens, usage.loaded_context_tokens) {
        (Some(used), Some(capacity)) => Some((
            format!(
                "Runner context {} / {} tokens",
                format_token_count(used),
                format_token_count(capacity)
            ),
            "Prompt and generated tokens for the last response, out of the context Ollama allocated for the runner.",
        )),
        (None, Some(capacity)) => Some((
            format!("Runner context {} tokens", format_token_count(capacity)),
            "Context allocated by Ollama for the loaded model.",
        )),
        (Some(used), None) => Some((
            format!("Last response {} tokens", format_token_count(used)),
            "Prompt and generated tokens reported by Ollama for the last response.",
        )),
        (None, None) => None,
    };
    if let Some(requested) = usage.requested_context_tokens {
        match &mut detail {
            Some((text, _)) if usage.loaded_context_tokens != Some(requested) => {
                text.push_str(&format!(" · next turn {}", format_token_count(requested)));
            }
            Some(_) => {}
            None => {
                detail = Some((
                    format!("Target context {} tokens", format_token_count(requested)),
                    "Context window requested for the next turn from the thread or model default.",
                ));
            }
        }
    }
    if let Some((context, _)) = &detail {
        status.push_str(" · ");
        status.push_str(context);
    }
    let response = ui.add(
        Label::new(RichText::new(&status).weak().size(12.0))
            .truncate()
            .show_tooltip_when_elided(false),
    );
    let tooltip = match detail {
        Some((_, explanation)) => format!("{status}\n{explanation}"),
        None => status,
    };
    response.on_hover_text(tooltip);
}

fn show_models(ui: &mut Ui, app: &mut MyApp) {
    if app.agent_chat.rules.is_none() && app.agent_chat.rules_error.is_none() {
        app.agent_chat.reload_approvals();
    }
    ui.heading("Installed models");
    if let Some(server) = &app.agent_chat.models.server {
        ui.weak(server.to_string());
    }
    show_model_status(ui, app);
    let global_result_tokens = app.agent_chat.rules.as_ref().map_or_else(
        || AgentChatSettings::default().max_result_tokens,
        |rules| rules.settings.max_result_tokens,
    );
    let catalogue = &app.agent_chat.models;
    if catalogue.models.is_empty() {
        return;
    }
    ui.add_space(8.0);
    let sort_id = ui.make_persistent_id(("agent-installed-models", "sort"));
    let mut sort = ui
        .data(|data| data.get_temp::<ReflectedTableSort>(sort_id))
        .unwrap_or(ReflectedTableSort::UNSORTED);
    let mut models: Vec<_> = catalogue.models.iter().collect();
    let size_label = |model: &OllamaModel| format!("{:.1} MiB", model.size as f64 / 1_048_576.0);
    let runner_context = |model: &OllamaModel| {
        catalogue
            .loaded_context_length(&model.name)
            .or_else(|| catalogue.configured_context_length(model))
    };
    let context_key =
        |length: Option<u64>| sort.text_key(&length.map(format_token_count).unwrap_or_default());
    match sort.column {
        0 => models.sort_by_cached_key(|model| sort.text_key(model.name.as_str())),
        1 if sort.from_right => {
            models.sort_by_cached_key(|model| sort.text_key(&size_label(model)));
        }
        1 => models.sort_by_key(|model| model.size),
        2 if sort.from_right => {
            models.sort_by_cached_key(|model| context_key(catalogue.model_maximum_context(model)));
        }
        2 => models.sort_by_key(|model| catalogue.model_maximum_context(model)),
        3 if sort.from_right => {
            models.sort_by_cached_key(|model| context_key(runner_context(model)));
        }
        3 => models.sort_by_key(|model| runner_context(model)),
        6 => models.sort_by_cached_key(|model| sort.text_key(&capabilities_label(model))),
        _ => {}
    }
    if sort.descending {
        models.reverse();
    }
    let rows: Vec<_> = models
        .into_iter()
        .map(|model| {
            (
                model.clone(),
                catalogue.model_maximum_context(model),
                catalogue.loaded_context_length(&model.name),
                catalogue.configured_context_length(model),
            )
        })
        .collect();
    show_inventory_table(ui, |table| {
        table
            .id_salt("agent-installed-models")
            .column(Column::initial(180.0).clip(true))
            .column(Column::initial(96.0).clip(true))
            .column(Column::initial(104.0).clip(true))
            .column(Column::initial(126.0).clip(true))
            .column(Column::initial(220.0).clip(true))
            .column(Column::initial(185.0).clip(true))
            .column(Column::remainder().clip(true))
            .header(28.0, |mut header| {
                for (column, label) in [
                    "Model",
                    "Size",
                    "Model maximum",
                    "Runner context",
                    "Default context",
                    "Result share limit",
                    "Capabilities",
                ]
                .into_iter()
                .enumerate()
                {
                    header.col(|ui| {
                        if column == 4 || column == 5 {
                            ui.label(label);
                        } else {
                            sort.show_column_header(ui, label, column, sort_id);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(34.0, rows.len(), |mut row| {
                    let (model, maximum, runner, configured) = &rows[row.index()];
                    row.col(|ui| {
                        ui.add(Label::new(model.name.as_str()).truncate());
                    });
                    row.col(|ui| {
                        ui.label(size_label(model));
                    });
                    row.col(|ui| {
                        if let Some(maximum) = maximum {
                            ui.label(format_token_count(*maximum))
                                .on_hover_text("Maximum token context advertised by the model");
                        } else {
                            ui.weak("—").on_hover_text("Model maximum unavailable");
                        }
                    });
                    row.col(|ui| {
                        if let Some(loaded) = runner {
                            ui.label(format_token_count(*loaded))
                                .on_hover_text("Runner context last reported by Ollama");
                        } else if let Some(configured) = configured {
                            ui.add(Label::new(format!("{} configured", format_token_count(*configured))).truncate())
                                .on_hover_text("Saved Modelfile num_ctx. Actual allocation becomes available when the model runs.");
                        } else {
                            ui.weak("—")
                                .on_hover_text("No loaded context or saved Modelfile override reported by Ollama");
                        }
                    });
                    row.col(|ui| {
                        let defaults = app
                            .agent_chat
                            .rules
                            .as_ref()
                            .map(|rules| rules.model_defaults(model.name.as_str()))
                            .unwrap_or_default();
                        edit_model_context_default(ui, app, model.name.as_str(), *maximum, defaults);
                    });
                    row.col(|ui| {
                        let defaults = app
                            .agent_chat
                            .rules
                            .as_ref()
                            .map(|rules| rules.model_defaults(model.name.as_str()))
                            .unwrap_or_default();
                        edit_model_result_default(
                            ui,
                            app,
                            model.name.as_str(),
                            global_result_tokens,
                            defaults,
                        );
                    });
                    row.col(|ui| {
                        let description = capabilities_label(model);
                        ui.add(Label::new(&description).truncate())
                            .on_hover_text(description);
                    });
                });
            });
    });
}

fn edit_model_context_default(
    ui: &mut Ui,
    app: &mut MyApp,
    model: &str,
    maximum: Option<u64>,
    defaults: AgentModelDefaults,
) {
    let edit_id = ui.make_persistent_id(("model-context-default", model));
    let mut custom = defaults.context_tokens.is_some();
    let mut save = None;
    let label = if custom {
        "Custom"
    } else if maximum.is_some() {
        "Model maximum"
    } else {
        "Ollama default"
    };
    if ui.checkbox(&mut custom, label).changed() {
        let context_tokens = if custom {
            Some(maximum.unwrap_or(32_768))
        } else {
            None
        };
        ui.data_mut(|data| data.remove::<u64>(edit_id));
        save = Some(AgentModelDefaults {
            context_tokens,
            max_result_tokens: defaults.max_result_tokens,
        });
    }
    if custom && let Some(current) = defaults.context_tokens {
        let maximum_value = maximum.unwrap_or(u64::MAX).max(1024);
        let mut value = ui
            .data(|data| data.get_temp::<u64>(edit_id))
            .unwrap_or(current)
            .clamp(1024, maximum_value);
        let response = ui.add(
            DragValue::new(&mut value)
                .speed(1024.0)
                .range(1024..=maximum_value)
                .suffix(" tok"),
        );
        if response.changed() {
            ui.data_mut(|data| data.insert_temp(edit_id, value));
        }
        if response.drag_stopped() || response.lost_focus() {
            ui.data_mut(|data| data.remove::<u64>(edit_id));
            save = Some(AgentModelDefaults {
                context_tokens: Some(value),
                max_result_tokens: defaults.max_result_tokens,
            });
        }
    }
    if let Some(maximum) = maximum
        && defaults.context_tokens != Some(maximum)
        && ui
            .small_button("Max")
            .on_hover_text(format!(
                "Set this model's default context to its maximum ({} tokens)",
                format_token_count(maximum)
            ))
            .clicked()
    {
        ui.data_mut(|data| data.remove::<u64>(edit_id));
        save = Some(AgentModelDefaults {
            context_tokens: Some(maximum),
            max_result_tokens: defaults.max_result_tokens,
        });
    }
    if let Some(defaults) = save {
        save_model_defaults(app, model, defaults);
    }
}

fn edit_model_result_default(
    ui: &mut Ui,
    app: &mut MyApp,
    model: &str,
    inherited: usize,
    defaults: AgentModelDefaults,
) {
    let edit_id = ui.make_persistent_id(("model-result-default", model));
    let mut custom = defaults.max_result_tokens.is_some();
    let mut save = None;
    let label = if custom {
        "Custom".to_owned()
    } else {
        format!("Inherit ({} tok)", format_token_count(inherited as u64))
    };
    if ui.checkbox(&mut custom, label).changed() {
        let max_result_tokens = if custom { Some(inherited) } else { None };
        ui.data_mut(|data| data.remove::<usize>(edit_id));
        save = Some(AgentModelDefaults {
            context_tokens: defaults.context_tokens,
            max_result_tokens,
        });
    }
    if custom && let Some(current) = defaults.max_result_tokens {
        let mut value = ui
            .data(|data| data.get_temp::<usize>(edit_id))
            .unwrap_or(current);
        let response = ui.add(DragValue::new(&mut value).speed(128.0).suffix(" tok"));
        if response.changed() {
            ui.data_mut(|data| data.insert_temp(edit_id, value));
        }
        if response.drag_stopped() || response.lost_focus() {
            ui.data_mut(|data| data.remove::<usize>(edit_id));
            save = Some(AgentModelDefaults {
                context_tokens: defaults.context_tokens,
                max_result_tokens: Some(value),
            });
        }
    }
    if let Some(defaults) = save {
        save_model_defaults(app, model, defaults);
    }
}

fn save_model_defaults(app: &mut MyApp, model: &str, defaults: AgentModelDefaults) {
    match app
        .agent_chat
        .approval_store()
        .set_model_defaults(model, defaults)
    {
        Ok(policy) => {
            app.agent_chat.rules = Some(policy);
            app.agent_chat.rules_error = None;
        }
        Err(error) => {
            app.agent_chat.rules_error =
                Some(capture_gui_failure(error, "Could not save model defaults"));
        }
    }
}

fn capabilities_label(model: &OllamaModel) -> String {
    let mut description = capabilities(model);
    if model.remote_model.is_some() || model.remote_host.is_some() {
        description.push_str(" · Remote");
    }
    description
}

fn capabilities(model: &OllamaModel) -> String {
    if model.capabilities.is_empty() {
        return "Capabilities unavailable".to_owned();
    }
    model
        .capabilities
        .iter()
        .map(OllamaModelCapability::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

fn show_tools(ui: &mut Ui, chat: &mut AgentChat) {
    if ui.button("Reload approvals").clicked() {
        chat.reload_approvals();
    }
    if let Some(error) = &chat.rules_error {
        ui.collapsing("Approval preferences error", |ui| {
            DiagnosticReportView::new(error).show(ui)
        });
    }
    let Some(rules) = &chat.rules else {
        return;
    };
    ui.weak("Commands use the latest saved rules. Other changes apply to new turns.");
    ui.add_space(8.0);
    let apply_limits = show_result_limits(
        ui,
        rules.settings,
        &mut chat.max_result_tokens_edit,
        &mut chat.unknown_context_tokens_edit,
    );
    ui.add_space(12.0);
    ui.heading("Approvals");
    let mut force_approval = rules.settings.force_approval;
    let approval_changed = ui
        .checkbox(&mut force_approval, "Require approval")
        .on_hover_text("Ask before operations set to Always allow. Denied operations stay blocked.")
        .changed();
    let mut read_only = rules.settings.read_only;
    let read_only_changed = ui
        .checkbox(&mut read_only, "Read-only shell")
        .on_hover_text("Allow reads and transformations. Applies to new turns.")
        .changed();
    let rule_review = show_rule_reviews(ui, rules.rule_records())
        .map(|(record, enabled)| (record.id.clone(), record.current.revision, enabled));
    ui.add_space(6.0);
    let proposed_rule = show_shell_rule_authoring(ui, &mut chat.shell_rule_draft);
    ui.add_space(8.0);
    let commands = match AgentShellCommand::catalogue() {
        Ok(commands) => commands,
        Err(error) => {
            ui.label(format!("Could not load agent commands: {error:#}"));
            return;
        }
    };
    let gates = [
        (
            AgentApprovalTarget::ShellTool,
            AgentApprovalTarget::SHELL_TOOL_NAME.to_owned(),
            "Ollama tool",
            "Parse and validate a proposed shell pipeline.",
            false,
        ),
        (
            AgentApprovalTarget::ToolResult,
            "Share tool result".to_owned(),
            "Disclosure",
            "Send the result to the model when it fits the context budget.",
            false,
        ),
    ];
    let approvals: Vec<_> = gates
        .into_iter()
        .chain(commands.iter().map(|command| {
            (
                AgentApprovalTarget::Command(command.name.clone()),
                command.display_name(),
                if command.writes_approval_rules() {
                    "Rule change"
                } else if command.requires_interactive_approval() {
                    "Interactive sign-in"
                } else {
                    "Command fallback"
                },
                command.description.as_str(),
                command.requires_interactive_approval(),
            )
        }))
        .map(
            |(target, operation, gate, description, requires_confirmation)| {
                let configured = rules.configured_rule(&target);
                let current = if requires_confirmation && configured == AgentApprovalRule::Allow {
                    AgentApprovalRule::Ask
                } else {
                    configured
                };
                (
                    target,
                    operation,
                    gate,
                    description,
                    requires_confirmation,
                    current,
                )
            },
        )
        .collect();
    let sort_id = ui.make_persistent_id(("agent-approvals", "sort"));
    let mut sort = ui
        .data(|data| data.get_temp::<ReflectedTableSort>(sort_id))
        .unwrap_or(ReflectedTableSort::UNSORTED);
    let mut order: Vec<_> = (0..approvals.len()).collect();
    if sort != ReflectedTableSort::UNSORTED {
        order.sort_by_cached_key(|&index| {
            let (_, operation, gate, _, _, current) = &approvals[index];
            let text = match sort.column {
                0 => operation.as_str(),
                1 => *gate,
                _ => current.label(),
            };
            sort.text_key(text)
        });
        if sort.descending {
            order.reverse();
        }
    }
    let mut changed = None;
    show_inventory_table(ui, |table| {
        table
            .id_salt("agent-approvals")
            .column(Column::initial(180.0).clip(true))
            .column(Column::initial(135.0).clip(true))
            .column(Column::remainder().clip(true))
            .header(28.0, |mut header| {
                for (column, label) in ["Operation", "Gate", "Decision"].into_iter().enumerate() {
                    header.col(|ui| sort.show_column_header(ui, label, column, sort_id));
                }
            })
            .body(|body| {
                body.rows(34.0, order.len(), |mut row| {
                    let (target, operation, gate, description, requires_confirmation, current) =
                        &approvals[order[row.index()]];
                    let mut rule = *current;
                    row.col(|ui| {
                        ui.add(Label::new(RichText::new(operation).monospace()).truncate())
                            .on_hover_text(*description);
                    });
                    row.col(|ui| {
                        ui.label(*gate);
                    });
                    row.col(|ui| {
                        ComboBox::from_id_salt(operation)
                            .selected_text(rule.label())
                            .show_ui(ui, |ui| {
                                for choice in AgentApprovalRule::ALL.into_iter().filter(|choice| {
                                    !*requires_confirmation || *choice != AgentApprovalRule::Allow
                                }) {
                                    ui.selectable_value(&mut rule, choice, choice.label());
                                }
                            });
                    });
                    if rule != *current {
                        changed = Some((target.clone(), rule));
                    }
                });
            });
    });
    if apply_limits || approval_changed || read_only_changed {
        let store = chat.approval_store();
        match store.update_settings(|settings| {
            if apply_limits {
                if let Some(tokens) = chat.max_result_tokens_edit {
                    settings.max_result_tokens = tokens;
                }
                if let Some(tokens) = chat.unknown_context_tokens_edit {
                    settings.unknown_context_tokens = tokens;
                }
            }
            if approval_changed {
                settings.force_approval = force_approval;
            }
            if read_only_changed {
                settings.read_only = read_only;
            }
        }) {
            Ok(policy) => {
                if apply_limits {
                    chat.max_result_tokens_edit = None;
                    chat.unknown_context_tokens_edit = None;
                }
                chat.rules = Some(policy);
                chat.rules_error = None;
            }
            Err(error) => {
                chat.rules_error = Some(capture_gui_failure(
                    error,
                    "Could not save Agent Chat settings",
                ));
            }
        }
    }
    if let Some((target, rule)) = changed {
        match chat.approval_store().set(&target, rule) {
            Ok(policy) => {
                chat.rules = Some(policy);
                chat.rules_error = None;
            }
            Err(error) => {
                chat.rules_error =
                    Some(capture_gui_failure(error, "Could not save agent approval"));
            }
        }
    }
    if let Some((id, revision, enabled)) = rule_review {
        match chat.approval_store().review_rule(&id, revision, enabled) {
            Ok(policy) => {
                chat.rules = Some(policy);
                chat.rules_error = None;
            }
            Err(error) => {
                // Refresh the revision after a concurrent CLI or window change.
                chat.reload_approvals();
                chat.rules_error = Some(capture_gui_failure(error, "Could not save rule review"));
            }
        }
    }
    if let Some((id, expression, description)) = proposed_rule {
        match chat
            .approval_store()
            .propose_shell_rule(id.as_ref(), expression, description)
        {
            Ok(_) => {
                chat.reload_approvals();
            }
            Err(error) => {
                chat.rules_error = Some(capture_gui_failure(
                    error,
                    "Could not save shell rule proposal",
                ));
            }
        }
    }
}

fn show_result_limits(
    ui: &mut Ui,
    settings: AgentChatSettings,
    max_result_tokens_edit: &mut Option<usize>,
    unknown_context_tokens_edit: &mut Option<usize>,
) -> bool {
    ui.heading("Tool result limits");
    Grid::new("agent-tool-result-limits")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Maximum per result");
            let mut tokens = max_result_tokens_edit.unwrap_or(settings.max_result_tokens);
            if ui
                .add(DragValue::new(&mut tokens).speed(128).suffix(" tokens"))
                .on_hover_text(
                    "Maximum estimated tokens shared for one tool result. Per-model defaults on the Models page and per-thread overrides in Limits inherit from this global default. Zero disables sharing.",
                )
                .changed()
            {
                *max_result_tokens_edit =
                    (tokens != settings.max_result_tokens).then_some(tokens);
            }
            ui.end_row();

            ui.label("Fallback when context is unknown");
            let mut tokens =
                unknown_context_tokens_edit.unwrap_or(settings.unknown_context_tokens);
            if ui
                .add(DragValue::new(&mut tokens).speed(128).suffix(" tokens"))
                .on_hover_text(
                    "Total estimated tokens available between model replies when the active context window is unknown.",
                )
                .changed()
            {
                *unknown_context_tokens_edit =
                    (tokens != settings.unknown_context_tokens).then_some(tokens);
            }
            ui.end_row();
        });
    ui.weak(
        "The runner's remaining context headroom can further reduce the limit. Per-model defaults and per-thread overrides inherit from these global values.",
    );
    ui.add_enabled(
        max_result_tokens_edit.is_some() || unknown_context_tokens_edit.is_some(),
        Button::new("Apply limits"),
    )
    .clicked()
}

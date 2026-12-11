use super::agent_chat::AgentChat;
use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_composer::attach_dropped_images;
use super::agent_chat_composer::show_composer;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_model_status::show_model_status;
use super::agent_chat_prompt_ui::show_system_prompt;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_rule_reviews::show_rule_reviews;
use super::agent_chat_rule_reviews::show_shell_rule_authoring;
use super::agent_chat_thread::AgentChatThread;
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
use crate::format_token_count::format_token_count;
use crate::icons::page_icon;
use crate::inventory_table::show_inventory_table;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelCapability;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::AgentChatSettings;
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
use eframe::egui::scroll_area::DragScroll;
use eframe::egui::scroll_area::ScrollSource;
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
    if app.agent_chat.rules.is_none() && app.agent_chat.rules_error.is_none() {
        app.agent_chat.reload_approvals();
    }
    if !app.agent_chat.models.was_requested() {
        app.load_agent_chat_models(ui.ctx(), AgentChatModelLoad::Initial);
    }
    let dropped_images = AgentChatAttachment::take_dropped_images(ui.ctx(), ui.max_rect());
    let tab = app.tabs.active_id();
    let picker_id = ui.make_persistent_id(("paired-agent-model-picker", notebook_id));
    let mut picking_model = ui.data(|data| data.get_temp::<bool>(picker_id).unwrap_or(false));

    let paired_indices: Vec<usize> = app
        .agent_chat
        .threads
        .iter()
        .enumerate()
        .filter_map(|(idx, thread)| (thread.notebook_id == Some(notebook_id)).then_some(idx))
        .collect();
    let selected_index = app
        .agent_chat
        .selected
        .get(&tab)
        .copied()
        .filter(|idx| paired_indices.contains(idx))
        .or_else(|| paired_indices.first().copied())
        .or_else(|| {
            if picking_model {
                None
            } else {
                app.agent_chat
                    .ensure_paired_thread(notebook_id, notebook_title, agent_profile_id)
            }
        });
    if let Some(index) = selected_index {
        app.agent_chat.selected.insert(tab, index);
        if let Some(thread) = app.agent_chat.threads.get_mut(index) {
            thread.profile_id = agent_profile_id.clone();
        }
    }

    let mut open_settings = None;
    ui.horizontal_wrapped(|ui| {
        ui.strong("Agent Chat");
        if paired_indices.len() > 1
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
                    for &idx in &paired_indices {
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
            let rules = app.agent_chat.rules.as_ref();
            if let Some(thread) = app.agent_chat.threads.get_mut(index) {
                ui.checkbox(&mut thread.show_turn_meter, "Turn meter")
                    .on_hover_text(
                        "Append a concise [turn | context | elapsed] line to tool outputs",
                    );
                show_thread_options(ui, thread);
                show_thread_copy_menu(ui, thread, rules, app.executor.cancellation());
            }
        }
        if ui
            .add(Button::new("Switch model").frame_when_inactive(false))
            .clicked()
        {
            picking_model = !picking_model;
        }
        if ui
            .add(Button::new("Models").frame_when_inactive(false))
            .clicked()
        {
            open_settings = Some(PortalPage::AgentChatModels);
        }
        if ui
            .add(Button::new("Rules").frame_when_inactive(false))
            .clicked()
        {
            open_settings = Some(PortalPage::AgentChatTools);
        }
        if ui
            .add(Button::new("Prompt").frame_when_inactive(false))
            .clicked()
        {
            open_settings = Some(PortalPage::AgentChatPrompt);
        }
    });
    if let Some(page) = open_settings {
        app.navigate_current_tab(PortalTabTarget::Page(page));
        return;
    }
    ui.separator();

    if picking_model || selected_index.is_none() {
        let mut pending_images = dropped_images;
        if let Some(mut thread) = show_paired_model_picker(
            ui,
            app,
            notebook_id,
            notebook_title,
            agent_profile_id,
            &mut pending_images,
        ) {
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
        show_thread_status(ui, thread);
        ui.add_space(4.0);
    }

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

pub(crate) fn show_agent_chat(app: &mut MyApp, ui: &mut Ui, page: PortalPage) {
    if app.agent_chat.rules.is_none() && app.agent_chat.rules_error.is_none() {
        app.agent_chat.reload_approvals();
    }
    let awaiting_review = app.agent_chat.awaiting_rule_review_count();
    show_agent_chat_header_bar(
        ui,
        None,
        app.agent_chat.rules.as_ref(),
        app.executor.cancellation(),
    );
    match show_agent_chat_navigation(
        ui,
        page,
        &mut app.resource_navigation_expanded,
        awaiting_review,
    ) {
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

    if page == PortalPage::AgentChatModels && !app.agent_chat.models.was_requested() {
        app.load_agent_chat_models(ui.ctx(), AgentChatModelLoad::Initial);
    }

    match page {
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

fn show_agent_chat_navigation(
    ui: &mut Ui,
    page: PortalPage,
    expanded: &mut bool,
    awaiting_review: usize,
) -> Option<PortalTabOpen> {
    let show_labels = *expanded;
    let tools = if awaiting_review == 0 {
        "Rules & Profiles".to_owned()
    } else {
        format!("Rules ({awaiting_review})")
    };
    Panel::left(ui.make_persistent_id("agent-chat-navigation"))
        .exact_size(if show_labels { 174.0 } else { 44.0 })
        .resizable(false)
        .frame(Frame::NONE)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            sidebar_expansion_toggle(ui, expanded, "Notebooks and Agent navigation");
            [
                (PortalPage::Notebooks, "Notebooks"),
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
                    page == section,
                    show_labels,
                    || PortalTabTarget::Page(section),
                )
            })
            .last()
        })
        .inner
}

fn show_paired_model_picker(
    ui: &mut Ui,
    app: &mut MyApp,
    notebook_id: NotebookId,
    notebook_title: &str,
    agent_profile_id: &CommandProfileId,
    pending_images: &mut Vec<PathBuf>,
) -> Option<AgentChatThread> {
    ui.strong("Choose a model for this Notebook's Agent Chat");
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
                            match AgentChatThread::new_paired_for_notebook(
                                notebook_id,
                                notebook_title.to_owned(),
                                agent_profile_id.clone(),
                                server.clone(),
                                model.clone(),
                                catalogue.loaded_context_length(&model.name),
                                &prompt_store,
                                decision_log.clone(),
                            ) {
                                Ok(thread) => {
                                    ui.data_mut(|data| data.remove::<String>(error_id));
                                    selected = Some(thread);
                                }
                                Err(error) => {
                                    let error = capture_gui_failure(
                                        error,
                                        "Could not create paired Agent Chat thread",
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

    let approval_pending = thread
        .turn
        .as_ref()
        .is_some_and(|turn| turn.review.is_some());
    let deferred_permit_review_pending = thread
        .turn
        .as_ref()
        .and_then(|turn| turn.review.as_ref())
        .is_some_and(|review| review.has_deferred_permits());
    let result_review_pending = thread
        .turn
        .as_ref()
        .and_then(|turn| turn.review.as_ref())
        .is_some_and(|review| review.tool_result_index.is_some());
    let composer_height: f32 = if deferred_permit_review_pending {
        440.0
    } else if result_review_pending {
        372.0
    } else if approval_pending {
        226.0
    } else if thread.turn.is_some() {
        46.0
    } else if thread.attachments.is_empty() {
        147.0
    } else {
        240.0
    };
    let mut composer_refinement = None;
    let send = Panel::bottom(ui.make_persistent_id("agent-chat-composer"))
        .exact_size(composer_height.min(ui.available_height() * 0.72))
        .resizable(false)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(0, 8)))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("agent-chat-composer-content")
                .scroll_source(ScrollSource {
                    scroll_bar: true,
                    drag: DragScroll::Never,
                    mouse_wheel: true,
                })
                .content_margin(SCROLLBAR_GUTTER)
                .min_scrolled_height(0.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    show_composer(
                        ui,
                        thread,
                        app.executor.cancellation(),
                        navigation,
                        &mut composer_refinement,
                    )
                })
                .inner
        })
        .inner;
    if send {
        thread.start_from_ui(
            &app.executor,
            app.account_authentication_updates.subscribe(),
            &app.work_cache,
            &app.work_tracker,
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
    thread: Option<&mut AgentChatThread>,
    rules: Option<&AgentApprovalPolicy>,
    scope: &CancellationScope,
) {
    const HEADER_ROW_HEIGHT: f32 = 38.0;

    Frame::NONE
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), HEADER_ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        Image::new(page_icon(PortalPage::Notebooks))
                            .fit_to_exact_size(Vec2::splat(30.0)),
                    );
                    ui.label(RichText::new("Agent Chat").strong().size(22.0));
                    if let Some(thread) = thread {
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            show_thread_copy_menu(ui, thread, rules, scope);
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
                                    show_thread_status(ui, thread);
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

fn show_thread_status(ui: &mut Ui, thread: &AgentChatThread) {
    let usage = thread.context_usage();
    let mut status = format!("{} · {}", thread.model.name, capabilities(&thread.model));
    let detail = match (usage.last_used_tokens, usage.loaded_context_tokens) {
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
    ui.heading("Installed models");
    if let Some(server) = &app.agent_chat.models.server {
        ui.weak(server.to_string());
    }
    show_model_status(ui, app);
    if let Err(error) = app.agent_chat.models.load_contexts(
        &app.executor,
        &app.work_cache,
        &app.work_tracker,
        ui.ctx(),
    ) {
        tracing::debug!(%error, "Could not start reading Ollama model context metadata");
    }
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
        4 => models.sort_by_cached_key(|model| sort.text_key(&capabilities_label(model))),
        _ => {}
    }
    if sort.descending {
        models.reverse();
    }
    show_inventory_table(ui, |table| {
        table
            .id_salt("agent-installed-models")
            .column(Column::initial(180.0).clip(true))
            .column(Column::initial(112.0).clip(true))
            .column(Column::initial(115.0).clip(true))
            .column(Column::initial(145.0).clip(true))
            .column(Column::remainder().clip(true))
            .header(28.0, |mut header| {
                for (column, label) in
                    ["Model", "Size", "Model maximum", "Runner context", "Capabilities"]
                        .into_iter()
                        .enumerate()
                {
                    header.col(|ui| sort.show_column_header(ui, label, column, sort_id));
                }
            })
            .body(|body| {
                body.rows(28.0, models.len(), |mut row| {
                    let model = models[row.index()];
                    row.col(|ui| {
                        ui.add(Label::new(model.name.as_str()).truncate());
                    });
                    row.col(|ui| {
                        ui.label(size_label(model));
                    });
                    row.col(|ui| {
                        if let Some(maximum) = catalogue.model_maximum_context(model) {
                            ui.label(format_token_count(maximum))
                                .on_hover_text("Maximum token context advertised by the model");
                        } else {
                            ui.weak("—").on_hover_text("Model maximum unavailable");
                        }
                    });
                    row.col(|ui| {
                        if let Some(loaded) = catalogue.loaded_context_length(&model.name) {
                            ui.label(format_token_count(loaded))
                                .on_hover_text("Runner context last reported by Ollama");
                        } else if let Some(configured) = catalogue.configured_context_length(model) {
                            ui.add(Label::new(format!("{} configured", format_token_count(configured))).truncate())
                                .on_hover_text("Saved Modelfile num_ctx. Actual allocation becomes available when the model runs.");
                        } else {
                            ui.weak("—")
                                .on_hover_text("No loaded context or saved Modelfile override reported by Ollama");
                        }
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
        &mut chat.max_result_bytes_edit,
        &mut chat.unknown_context_bytes_edit,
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
                if let Some(bytes) = chat.max_result_bytes_edit {
                    settings.max_result_bytes = bytes;
                }
                if let Some(bytes) = chat.unknown_context_bytes_edit {
                    settings.unknown_context_bytes = bytes;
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
                    chat.max_result_bytes_edit = None;
                    chat.unknown_context_bytes_edit = None;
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
    max_result_bytes_edit: &mut Option<usize>,
    unknown_context_bytes_edit: &mut Option<usize>,
) -> bool {
    ui.heading("Tool result limits");
    Grid::new("agent-tool-result-limits")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Maximum per result");
            let mut bytes = max_result_bytes_edit.unwrap_or(settings.max_result_bytes);
            if ui
                .add(DragValue::new(&mut bytes).speed(64).suffix(" bytes"))
                .on_hover_text("Maximum serialized JSON size for one tool result. Zero disables sharing.")
                .changed()
            {
                *max_result_bytes_edit = (bytes != settings.max_result_bytes).then_some(bytes);
            }
            ui.end_row();

            ui.label("Fallback when context is unknown");
            let mut bytes = unknown_context_bytes_edit.unwrap_or(settings.unknown_context_bytes);
            if ui
                .add(DragValue::new(&mut bytes).speed(64).suffix(" bytes"))
                .on_hover_text(
                    "Total JSON bytes available between model replies when the active context window is unknown.",
                )
                .changed()
            {
                *unknown_context_bytes_edit =
                    (bytes != settings.unknown_context_bytes).then_some(bytes);
            }
            ui.end_row();
        });
    ui.weak("The model's remaining context can further reduce the limit.");
    ui.add_enabled(
        max_result_bytes_edit.is_some() || unknown_context_bytes_edit.is_some(),
        Button::new("Apply limits"),
    )
    .clicked()
}

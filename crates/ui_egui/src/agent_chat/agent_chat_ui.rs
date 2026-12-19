use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_composer::attach_dropped_images;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_model_status::show_model_status;
use super::agent_chat_prompt_ui::show_system_prompt;
use super::agent_chat_rule_reviews::show_rule_reviews;
use super::agent_chat_rule_reviews::show_shell_rule_authoring;
use super::agent_chat_state::AgentChat;
use crate::app::MyApp;
use crate::background_load;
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
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::AgentChatSettings;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::AgentModelDefaults;
use cloud_terrastodon_shell::AgentRuleReviewDecision;
use cloud_terrastodon_shell::AgentShellCommand;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::ComboBox;
use eframe::egui::DragValue;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Image;
use eframe::egui::Label;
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
use teamy_tracing::gui::DiagnosticReportView;

fn show_chat_resource(app: &mut MyApp, ui: &mut Ui, target: PortalTabTarget) {
    let mut open = None;
    match target {
        PortalTabTarget::ChatCreate => {
            let key = ui.make_persistent_id("create-images");
            let mut images = ui
                .data_mut(|d| d.remove_temp::<Vec<PathBuf>>(key))
                .unwrap_or_default();
            let dropped = AgentChatAttachment::take_dropped_images(ui.ctx(), ui.max_rect());
            if app.agent_chat.creating.is_some() {
                // The worker already owns the original selection. Later drops
                // belong to the new composer, or to this form if creation fails.
                app.agent_chat.creating_drops.extend(dropped);
            } else {
                images.extend(dropped);
            }
            if let Some(result) = background_load::receive(&mut app.agent_chat.creating) {
                match result {
                    Ok((target, vision)) => {
                        if let PortalTabTarget::Chat { id, .. } = &target
                            && !app.agent_chat.creating_drops.is_empty()
                        {
                            let composer = app.agent_chat.composers.entry(*id).or_default();
                            composer.vision = vision;
                            attach_dropped_images(
                                ui,
                                composer,
                                std::mem::take(&mut app.agent_chat.creating_drops),
                            );
                        }
                        images.clear();
                        app.agent_chat.creating_error = None;
                        open = Some(target)
                    }
                    Err(error) => {
                        images.append(&mut app.agent_chat.creating_drops);
                        app.agent_chat.creating_error =
                            Some(capture_gui_failure(error, "Could not create chat"));
                    }
                }
            }
            if let Some(error) = &app.agent_chat.creating_error {
                DiagnosticReportView::new(error).show(ui);
                if ui.button("Dismiss").clicked() {
                    app.agent_chat.creating_error = None;
                }
            }
            let creating = app.agent_chat.creating.is_some() || open.is_some();
            if let Some(model) = ui
                .add_enabled_ui(!creating, |ui| show_chat_model_picker(ui, app, &mut images))
                .inner
            {
                let rules = app.agent_chat.approval_store();
                let images = images.clone();
                app.agent_chat.creating = Some(background_load::launch(ui, move || {
                    let attachments = images
                        .iter()
                        .map(|path| AgentChatAttachment::from_file(path).map(|(image, _)| image))
                        .collect::<eyre::Result<Vec<_>>>()?;
                    let vision = model.capabilities.contains(&OllamaModelCapability::Vision);
                    let target = super::durable_chat::create(
                        &rules,
                        model.name,
                        "New chat".into(),
                        attachments,
                    )?;
                    Ok((target, vision))
                }));
            }
            ui.data_mut(|d| d.insert_temp(key, images));
        }
        PortalTabTarget::Chat { id, view } => {
            app.agent_chat.selected.insert(app.tabs.active_id(), id);
            if let Err(e) = super::durable_chat::show_tab(app, ui, id, view) {
                ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
            }
        }
        _ => {
            ui.horizontal(|ui| {
                ui.heading("Chats");
                if ui.button("+ Create chat").clicked() {
                    open = Some(PortalTabTarget::ChatCreate);
                }
            });
            match super::durable_chat::inventory(app, ui) {
                Ok(Some(0)) => {
                    ui.weak("Create a chat to start a conversation.");
                }
                Ok(_) => {}
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                }
            }
        }
    }
    if let Some(target) = open {
        app.navigate_current_tab(target);
    }
}

pub(crate) fn show_agent_chat(app: &mut MyApp, ui: &mut Ui, target: PortalTabTarget) {
    let page = target.page();
    app.agent_chat
        .poll_rules(ui.ctx(), &app.work_tracker, app.executor.cancellation());
    let awaiting_review = app.agent_chat.awaiting_rule_review_count();
    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    let chat = if let PortalTabTarget::Chat { id, .. } = &target {
        Some((
            app.agent_chat.chat_title(*id).unwrap_or("Loading chat…"),
            *id,
        ))
    } else {
        None
    };
    show_agent_chat_header_bar(ui, chat);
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
                .show(ui, |ui| show_system_prompt(ui, app))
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
                let mut open = None;
                for (tab, icon) in [
                    (ChatView::Conversation, PortalPage::AgentChat),
                    (ChatView::Drafts, PortalPage::AgentChatPrompt),
                    (ChatView::Permissions, PortalPage::AgentChatTools),
                    (ChatView::Settings, PortalPage::AgentChatPrompt),
                    (ChatView::Limits, PortalPage::AgentChatModels),
                ] {
                    open = navigation_tile(
                        ui,
                        tab.label(),
                        page_icon(icon),
                        *view == tab
                            || (*view == ChatView::History && tab == ChatView::Conversation),
                        show_labels,
                        || PortalTabTarget::Chat { id: *id, view: tab },
                    )
                    .or(open);
                }
                return open;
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
    pending_images: &mut Vec<PathBuf>,
) -> Option<OllamaModel> {
    ui.horizontal(|ui| {
        ui.strong("Choose a model to start a new chat");
        if app.agent_chat.creating.is_some() {
            ui.weak("Creating chat...");
        }
    });
    show_model_status(ui, app);
    let catalogue = &app.agent_chat.models;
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
        .id_salt("model-cards")
        .show(ui, |ui| {
            let gap = 8.0;
            let width = ui.available_width();
            let columns = ((width + gap) / (180.0 + gap)).floor().clamp(1.0, 3.0) as usize;
            let card_width = ((width + gap) / columns as f32 - gap).min(280.0);
            Grid::new("model-grid")
                .num_columns(columns)
                .spacing([gap, gap])
                .show(ui, |ui| {
                    let mut selected = None;
                    for (index, model) in catalogue.models.iter().enumerate() {
                        if show_model_card(ui, model, card_width, !pending_images.is_empty()) {
                            selected = Some(model.clone());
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

pub(super) fn show_agent_chat_header_bar(ui: &mut Ui, chat: Option<(&str, AgentChatThreadId)>) {
    Frame::NONE
        .inner_margin(Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    Image::new(page_icon(PortalPage::AgentChat))
                        .fit_to_exact_size(Vec2::splat(30.0)),
                );
                ui.vertical(|ui| {
                    let title = chat.map_or("Agent Chat", |(title, _)| title);
                    ui.add(Label::new(RichText::new(title).strong().size(22.)).truncate())
                        .on_hover_text(title);
                    if let Some((_, id)) = chat {
                        let text = id.to_string();
                        if ui.link(&text).on_hover_text("Copy chat ID").clicked() {
                            ui.ctx().copy_text(text);
                        }
                    }
                });
            });
        });
}

fn show_models(ui: &mut Ui, app: &mut MyApp) {
    ui.horizontal(|ui| {
        ui.heading("Installed models");
        app.agent_chat.show_rules_status(ui);
    });
    if let Some(server) = &app.agent_chat.models.server {
        ui.weak(server.to_string());
    }
    show_model_status(ui, app);
    // Keep both cells editable for the whole frame, even after an earlier row starts a save.
    let editable = app.agent_chat.ready_rules().is_some();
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
                    let mut edited = None;
                    row.col(|ui| {
                        let Some(rules) = &app.agent_chat.rules else {
                            ui.weak("—");
                            return;
                        };
                        if !editable {
                            ui.disable();
                        }
                        let defaults = rules.model_defaults(model.name.as_str());
                        edited = edit_model_context_default(ui, model.name.as_str(), *maximum, defaults);
                    });
                    row.col(|ui| {
                        let Some(rules) = &app.agent_chat.rules else {
                            ui.weak("—");
                            return;
                        };
                        if !editable {
                            ui.disable();
                        }
                        let defaults = edited.unwrap_or_else(|| rules.model_defaults(model.name.as_str()));
                        let edited = edit_model_result_default(
                            ui,
                            model.name.as_str(),
                            rules.settings.max_result_tokens,
                            defaults,
                        ).or(edited);
                        if editable && let Some(defaults) = edited {
                            let model = model.name.clone();
                            app.agent_chat.update_rules(ui, move |store| {
                                store.set_model_defaults(model.as_str(), defaults)
                            });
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

fn edit_model_context_default(
    ui: &mut Ui,
    model: &str,
    maximum: Option<u64>,
    defaults: AgentModelDefaults,
) -> Option<AgentModelDefaults> {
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
    save
}

fn edit_model_result_default(
    ui: &mut Ui,
    model: &str,
    inherited: usize,
    defaults: AgentModelDefaults,
) -> Option<AgentModelDefaults> {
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
    save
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

pub(super) fn show_tools(ui: &mut Ui, chat: &mut AgentChat) {
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !chat.updating_rules() && (chat.rules.is_some() || chat.rules_error.is_some()),
                Button::new("Reload approvals"),
            )
            .clicked()
        {
            chat.reload_approvals();
            ui.ctx().request_repaint();
        }
        chat.show_rules_status(ui);
    });
    let Some(rules) = &chat.rules else {
        return;
    };
    if chat.ready_rules().is_none() {
        ui.disable();
    }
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
        .map(|(record, decision)| (record.id.clone(), record.current.revision, decision));
    ui.add_space(6.0);
    let proposed_rule = show_shell_rule_authoring(ui, &mut chat.shell_rule_draft);
    ui.add_space(8.0);
    let commands = match AgentShellCommand::catalogue() {
        Ok(commands) => commands,
        Err(error) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Could not load agent commands: {error:#}"),
            );
            &[]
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
    let mut changed = Vec::new();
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
                        changed.push((target.clone(), rule));
                    }
                });
            });
    });
    let settings_changed = apply_limits || approval_changed || read_only_changed;
    if settings_changed || !changed.is_empty() || rule_review.is_some() || proposed_rule.is_some() {
        let max = chat.max_result_tokens_edit;
        let unknown = chat.unknown_context_tokens_edit;
        if apply_limits {
            chat.max_result_tokens_edit = None;
            chat.unknown_context_tokens_edit = None;
        }
        chat.saving_shell_rule = proposed_rule.is_some();
        chat.update_rules(ui, move |store| {
            let mut saved = None;
            if settings_changed {
                saved = Some(store.update_settings(|settings| {
                    if apply_limits {
                        if let Some(tokens) = max {
                            settings.max_result_tokens = tokens;
                        }
                        if let Some(tokens) = unknown {
                            settings.unknown_context_tokens = tokens;
                        }
                    }
                    if approval_changed {
                        settings.force_approval = force_approval;
                    }
                    if read_only_changed {
                        settings.read_only = read_only;
                    }
                })?);
            }
            for (target, rule) in changed {
                saved = Some(store.set(&target, rule)?);
            }
            if let Some((id, revision, decision)) = rule_review {
                if decision == AgentRuleReviewDecision::Delete {
                    store.delete_rule(&id, revision)?;
                    saved = None;
                } else {
                    saved = Some(store.review_rule(
                        &id,
                        revision,
                        decision == AgentRuleReviewDecision::Enable,
                    )?);
                }
            }
            if let Some((id, expression, description)) = proposed_rule {
                store.propose_shell_rule(id.as_ref(), expression, description)?;
                saved = None;
            }
            match saved {
                Some(policy) => Ok(policy),
                None => store.load(),
            }
        });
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

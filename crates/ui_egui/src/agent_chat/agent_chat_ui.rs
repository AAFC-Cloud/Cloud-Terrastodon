use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_composer::attach_dropped_images;
use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_model_status::show_model_status;
use super::agent_chat_prompt_ui::show_system_prompt;
use super::agent_chat_state::AgentChat;
use super::rule_profiles::show_profiles;
use crate::app::MyApp;
use crate::background_load;
use crate::capture_gui_failure::capture_gui_failure;
use crate::diagnostic_page::show_diagnostic;
use crate::format_token_count::format_token_count;
use crate::inventory_table::show_inventory_table;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::AgentChatSettings;
use cloud_terrastodon_shell::AgentModelDefaults;
use cloud_terrastodon_shell::agent_chat::ChatModelEntry;
use cloud_terrastodon_shell::agent_chat::ChatModelSource;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::DragValue;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Label;
use eframe::egui::Margin;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use egui_extras::Column;
use std::path::PathBuf;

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
                        open = Some(PortalTabOpen::Current(target))
                    }
                    Err(error) => {
                        images.append(&mut app.agent_chat.creating_drops);
                        app.agent_chat.creating_error =
                            Some(capture_gui_failure(error, "Could not create chat"));
                    }
                }
            }
            if let Some(error) = &app.agent_chat.creating_error {
                show_diagnostic(ui, error);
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
                    let vision = model.supports_vision;
                    let target = super::durable_chat::create(
                        &rules,
                        model.selector,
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
                open = PortalTabOpen::from_navigation_response(&ui.button("+ Create chat"), || {
                    PortalTabTarget::ChatCreate
                });
                if ui.button("Refresh").clicked() {
                    app.agent_chat.inventory.generation =
                        app.agent_chat.inventory.generation.wrapping_add(1);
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
    match open {
        Some(PortalTabOpen::Current(target)) => app.navigate_current_tab(target),
        Some(open) => {
            open.apply(app);
        }
        None => {}
    }
}

pub(crate) fn show_agent_chat(app: &mut MyApp, ui: &mut Ui, target: PortalTabTarget) {
    let page = target.page();
    if page == PortalPage::AgentChatModels
        || matches!(
            target,
            PortalTabTarget::ChatCreate | PortalTabTarget::Chat { .. }
        )
    {
        if !app.agent_chat.models.was_requested() {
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
                .show(ui, |ui| show_profiles(ui, app, &target))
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

fn show_chat_model_picker(
    ui: &mut Ui,
    app: &mut MyApp,
    pending_images: &mut Vec<PathBuf>,
) -> Option<ChatModelEntry> {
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

fn show_model_card(ui: &mut Ui, model: &ChatModelEntry, width: f32, needs_vision: bool) -> bool {
    let unavailable = if model.remote {
        Some("Remote model")
    } else if !model.supports_completion {
        Some("Chat unavailable")
    } else if needs_vision && !model.supports_vision {
        Some("Image input unavailable")
    } else {
        None
    };
    let info = unavailable.map_or_else(|| model.capabilities_summary(), str::to_owned);
    let footer = match (&model.source, model.size_bytes, model.model_maximum_context) {
        (ChatModelSource::Ollama, Some(size), _) => {
            format!("Ollama · {:.1} GiB", size as f64 / 1_073_741_824.0)
        }
        (source, _, Some(ctx)) => {
            format!("{} · {} ctx", source.label(), format_token_count(ctx))
        }
        (source, _, None) => source.label().to_owned(),
    };
    let mut text = LayoutJob::default();
    text.wrap.max_width = (width - 24.0).max(1.0);
    text.append(
        &model.display_name,
        0.0,
        TextFormat::simple(FontId::proportional(16.0), ui.visuals().text_color()),
    );
    text.append(
        &format!("\n{info}\n{footer}"),
        0.0,
        TextFormat::simple(FontId::proportional(12.0), ui.visuals().weak_text_color()),
    );
    let card = Button::new(text)
        .min_size(Vec2::new(width, 82.0))
        .corner_radius(8)
        .stroke(ui.visuals().widgets.inactive.bg_stroke);
    ui.add_enabled(unavailable.is_none(), card)
        .tooltip_above(model.selector.as_str())
        .clicked()
}

fn show_models(ui: &mut Ui, app: &mut MyApp) {
    ui.horizontal(|ui| {
        ui.heading("Available models");
        app.agent_chat.show_rules_status(ui);
    });
    if let Some(server) = &app.agent_chat.models.server {
        ui.weak(format!(
            "Ollama: {server} · plus active CTMP model providers"
        ));
    }
    show_model_status(ui, app);
    ui.collapsing("Global tool result limits", |ui| {
        show_global_limits(ui, &mut app.agent_chat)
    });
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
    let size_label = |model: &ChatModelEntry| {
        model.size_bytes.map_or_else(
            || {
                model
                    .parameter_size
                    .clone()
                    .unwrap_or_else(|| "—".to_owned())
            },
            |size| format!("{:.1} MiB", size as f64 / 1_048_576.0),
        )
    };
    let runner_context = |model: &ChatModelEntry| {
        catalogue
            .loaded_context_length(model)
            .or_else(|| catalogue.configured_context_length(model))
    };
    let context_key =
        |length: Option<u64>| sort.text_key(&length.map(format_token_count).unwrap_or_default());
    match sort.column {
        0 => models.sort_by_cached_key(|model| sort.text_key(&model.display_name)),
        1 => models.sort_by_cached_key(|model| sort.text_key(model.source.label())),
        2 if sort.from_right => {
            models.sort_by_cached_key(|model| sort.text_key(&size_label(model)));
        }
        2 => models.sort_by_key(|model| model.size_bytes),
        3 if sort.from_right => {
            models.sort_by_cached_key(|model| context_key(catalogue.model_maximum_context(model)));
        }
        3 => models.sort_by_key(|model| catalogue.model_maximum_context(model)),
        4 if sort.from_right => {
            models.sort_by_cached_key(|model| context_key(runner_context(model)));
        }
        4 => models.sort_by_key(|model| runner_context(model)),
        7 => models.sort_by_cached_key(|model| sort.text_key(&model.capabilities_summary())),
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
                catalogue.loaded_context_length(model),
                catalogue.configured_context_length(model),
            )
        })
        .collect();
    show_inventory_table(ui, |table| {
        table
            .id_salt("agent-installed-models")
            .column(Column::initial(180.0).clip(true))
            .column(Column::initial(104.0).clip(true))
            .column(Column::initial(96.0).clip(true))
            .column(Column::initial(104.0).clip(true))
            .column(Column::initial(126.0).clip(true))
            .column(Column::initial(220.0).clip(true))
            .column(Column::initial(185.0).clip(true))
            .column(Column::remainder().clip(true))
            .header(28.0, |mut header| {
                for (column, label) in [
                    "Model",
                    "Provider",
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
                        if column == 5 || column == 6 {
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
                        ui.add(Label::new(&model.display_name).truncate())
                            .tooltip_above(model.selector.as_str());
                    });
                    row.col(|ui| {
                        ui.add(Label::new(model.source.label()).truncate());
                    });
                    row.col(|ui| {
                        ui.label(size_label(model));
                    });
                    row.col(|ui| {
                        if let Some(maximum) = maximum {
                            ui.label(format_token_count(*maximum))
                                .tooltip_above("Maximum token context advertised by the model");
                        } else {
                            ui.weak("—").tooltip_above("Model maximum unavailable");
                        }
                    });
                    row.col(|ui| {
                        if let Some(loaded) = runner {
                            ui.label(format_token_count(*loaded))
                                .tooltip_above("Active runner context reported by the provider");
                        } else if let Some(configured) = configured {
                            ui.add(Label::new(format!("{} configured", format_token_count(*configured))).truncate())
                                .tooltip_above("Saved Modelfile num_ctx. Actual allocation becomes available when the model runs.");
                        } else {
                            ui.weak("—")
                                .tooltip_above("No loaded context override reported by the provider");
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
                        let defaults = rules.model_defaults(model.selector.as_str());
                        edited = edit_model_context_default(
                            ui,
                            model.selector.as_str(),
                            *maximum,
                            defaults,
                        );
                    });
                    row.col(|ui| {
                        let Some(rules) = &app.agent_chat.rules else {
                            ui.weak("—");
                            return;
                        };
                        if !editable {
                            ui.disable();
                        }
                        let defaults = edited
                            .unwrap_or_else(|| rules.model_defaults(model.selector.as_str()));
                        let edited = edit_model_result_default(
                            ui,
                            model.selector.as_str(),
                            rules.settings.max_result_tokens,
                            defaults,
                        )
                        .or(edited);
                        if editable && let Some(defaults) = edited {
                            let selector = model.selector.clone();
                            app.agent_chat.update_rules(ui, move |store| {
                                store.set_model_defaults(selector.as_str(), defaults)
                            });
                        }
                    });
                    row.col(|ui| {
                        let description = model.capabilities_summary();
                        ui.add(Label::new(&description).truncate())
                            .tooltip_above(description);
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
        "Provider default"
    };
    if ui.add(ShellCheckbox::new(&mut custom, label)).changed() {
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
            .tooltip_above(format!(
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
    if ui.add(ShellCheckbox::new(&mut custom, label)).changed() {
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

fn show_global_limits(ui: &mut Ui, chat: &mut AgentChat) {
    let Some(settings) = chat.ready_rules().map(|policy| policy.settings) else {
        return;
    };
    if show_result_limits(
        ui,
        settings,
        &mut chat.max_result_tokens_edit,
        &mut chat.unknown_context_tokens_edit,
    ) {
        let max = chat.max_result_tokens_edit.take();
        let unknown = chat.unknown_context_tokens_edit.take();
        chat.update_rules(ui, move |store| {
            store.update_settings(|settings| {
                if let Some(tokens) = max {
                    settings.max_result_tokens = tokens;
                }
                if let Some(tokens) = unknown {
                    settings.unknown_context_tokens = tokens;
                }
            })
        });
    }
}

fn show_result_limits(
    ui: &mut Ui,
    settings: AgentChatSettings,
    max_result_tokens_edit: &mut Option<usize>,
    unknown_context_tokens_edit: &mut Option<usize>,
) -> bool {
    Grid::new("agent-tool-result-limits")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Maximum per result");
            let mut tokens = max_result_tokens_edit.unwrap_or(settings.max_result_tokens);
            if ui
                .add(DragValue::new(&mut tokens).speed(128).suffix(" tokens"))
                .tooltip_above(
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
                .tooltip_above(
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

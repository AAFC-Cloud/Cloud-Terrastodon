use super::agent_approval_policy::AgentApprovalPolicy;
use super::agent_approval_rule::AgentApprovalRule;
use super::agent_chat_model_catalogue::AgentChatModelCatalogue;
use super::agent_chat_thread::AgentChatThread;
use super::agent_chat_tool_handler::AgentChatToolHandler;
use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::icons::page_icon;
use crate::inventory_table::show_inventory_table;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelCapability;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_shell::AgentShellCommand;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::Frame;
use eframe::egui::Image;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::Panel;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextureHandle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use egui_extras::Column;
use teamy_tracing::gui::DiagnosticReportView;

pub(crate) fn show_agent_chat(app: &mut MyApp, ui: &mut Ui, page: PortalPage) {
    Frame::NONE
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    Image::new(page_icon(PortalPage::AgentChat))
                        .fit_to_exact_size(Vec2::splat(30.0)),
                );
                ui.label(RichText::new("Agent Chat").strong().size(22.0));
            });
        });
    match show_agent_chat_navigation(ui, page, &mut app.resource_navigation_expanded) {
        Some(PortalTabOpen::Current(target)) => {
            app.navigate_current_tab(target);
            return;
        }
        Some(PortalTabOpen::Background(target)) => {
            app.open_background_tab(target);
        }
        None => {}
    }

    if matches!(page, PortalPage::AgentChat | PortalPage::AgentChatModels)
        && !app.agent_chat.models.was_requested()
        && let Err(error) = app.agent_chat.models.load(
            &app.executor,
            &app.work_cache,
            &app.work_tracker,
            ui.ctx(),
            false,
        )
    {
        app.agent_chat.models.error =
            Some(capture_gui_failure(error, "Could not list Ollama models"));
    }

    match page {
        PortalPage::AgentChat => show_threads(app, ui),
        PortalPage::AgentChatModels => {
            CentralPanel::default()
                .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
                .show(ui, |ui| show_models(ui, &app.agent_chat.models))
                .inner
        }
        PortalPage::AgentChatTools => {
            CentralPanel::default()
                .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
                .show(ui, |ui| show_tools(ui, &mut app.agent_chat.rules))
                .inner
        }
        _ => {}
    }
}

fn show_agent_chat_navigation(
    ui: &mut Ui,
    page: PortalPage,
    expanded: &mut bool,
) -> Option<PortalTabOpen> {
    let show_labels = *expanded;
    Panel::left(ui.make_persistent_id("agent-chat-navigation"))
        .exact_size(if show_labels { 164.0 } else { 44.0 })
        .resizable(false)
        .frame(Frame::NONE)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            sidebar_expansion_toggle(ui, expanded, "Agent Chat navigation");
            [
                (PortalPage::AgentChat, "Threads"),
                (PortalPage::AgentChatModels, "Models"),
                (PortalPage::AgentChatTools, "Tools"),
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

fn show_threads(app: &mut MyApp, ui: &mut Ui) {
    let tab = app.tabs.active_id();
    let mut selected = app.agent_chat.selected.get(&tab).copied();
    Panel::left(ui.make_persistent_id("agent-chat-thread-list"))
        .exact_size((ui.available_width() * 0.35).min(188.0))
        .resizable(false)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 10)))
        .show(ui, |ui| {
            if ui.button("＋ New thread").clicked() {
                selected = None;
            }
            ui.add_space(8.0);
            ScrollArea::vertical()
                .id_salt("thread-list")
                .show(ui, |ui| {
                    for (index, thread) in app.agent_chat.threads.iter().enumerate().rev() {
                        let needs_review = thread
                            .turn
                            .as_ref()
                            .is_some_and(|turn| turn.review.is_some());
                        let label = if needs_review {
                            RichText::new(&thread.title).color(Color32::from_rgb(121, 77, 0))
                        } else {
                            RichText::new(&thread.title)
                        };
                        if ui
                            .add(
                                Button::selectable(selected == Some(index), label)
                                    .truncate()
                                    .min_size(Vec2::new(ui.available_width(), 30.0)),
                            )
                            .on_hover_text(if needs_review {
                                "Approval required"
                            } else {
                                thread.title.as_str()
                            })
                            .clicked()
                        {
                            selected = Some(index);
                        }
                    }
                });
        });

    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| {
            if let Some(index) = selected
                && app.agent_chat.threads.get(index).is_some()
            {
                app.agent_chat.selected.insert(tab, index);
                ui.push_id(("agent-chat-thread", index), |ui| {
                    show_thread(app, ui, index)
                });
            } else {
                app.agent_chat.selected.remove(&tab);
                if let Some(thread) = show_new_thread(ui, &app.agent_chat.models) {
                    let index = app.agent_chat.threads.len();
                    app.agent_chat.threads.push(thread);
                    app.agent_chat.selected.insert(tab, index);
                    ui.ctx().request_repaint();
                }
            }
        });
}

fn show_new_thread(ui: &mut Ui, catalogue: &AgentChatModelCatalogue) -> Option<AgentChatThread> {
    ui.heading("New thread");
    show_model_status(ui, catalogue);
    let server = catalogue.server.as_ref()?;
    if !catalogue.models.iter().any(can_start_chat) {
        if !catalogue.is_loading() && catalogue.error.is_none() && !catalogue.models.is_empty() {
            ui.label("No installed local model advertises chat support.");
        }
        return None;
    }

    let id = ui.make_persistent_id("agent-chat-new-model");
    let mut selected = ui.data(|data| data.get_temp::<OllamaModelName>(id));
    ComboBox::from_id_salt("new-thread-model")
        .selected_text(
            selected
                .as_ref()
                .map_or("Choose a model", OllamaModelName::as_str),
        )
        .width(ui.available_width().min(340.0))
        .show_ui(ui, |ui| {
            for model in catalogue
                .models
                .iter()
                .filter(|model| can_start_chat(model))
            {
                ui.selectable_value(
                    &mut selected,
                    Some(model.name.clone()),
                    format!("{} · {}", model.name, capabilities(model)),
                );
            }
        });
    if let Some(name) = &selected {
        ui.data_mut(|data| data.insert_temp(id, name.clone()));
    }
    let model = selected.and_then(|name| {
        catalogue
            .models
            .iter()
            .find(|model| model.name == name && can_start_chat(model))
    });
    if ui
        .add_enabled(model.is_some(), Button::new("Start thread"))
        .clicked()
    {
        return model.map(|model| AgentChatThread::new(server.clone(), model.clone()));
    }
    None
}

fn show_thread(app: &mut MyApp, ui: &mut Ui, index: usize) {
    let Some(thread) = app.agent_chat.threads.get_mut(index) else {
        return;
    };
    ui.heading(&thread.title);
    ui.weak(format!(
        "{} · {}",
        thread.model.name,
        capabilities(&thread.model)
    ));
    ui.add_space(6.0);

    let approval_pending = thread
        .turn
        .as_ref()
        .is_some_and(|turn| turn.review.is_some());
    let composer_height: f32 = if approval_pending {
        226.0
    } else if thread.turn.is_some() {
        46.0
    } else if thread.attachments.is_empty() {
        122.0
    } else {
        214.0
    };
    let send = Panel::bottom(ui.make_persistent_id("agent-chat-composer"))
        .exact_size(composer_height.min(ui.available_height() * 0.72))
        .resizable(false)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(0, 8)))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("agent-chat-composer-content")
                .min_scrolled_height(0.0)
                .auto_shrink([false, false])
                .show(ui, |ui| show_composer(ui, thread))
                .inner
        })
        .inner;
    if send
        && let Err(error) = thread.start(
            &app.executor,
            &app.work_cache,
            &app.work_tracker,
            ui.ctx(),
            app.agent_chat.rules.clone(),
        )
    {
        thread.error = Some(capture_gui_failure(
            error,
            "Could not start Agent Chat reply",
        ));
    }

    ScrollArea::vertical()
        .id_salt("agent-chat-transcript")
        .stick_to_bottom(true)
        .min_scrolled_height(0.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for entry in &thread.entries {
                show_message(ui, entry.label, &entry.text);
                if !entry.thumbnails.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for (index, thumbnail) in entry.thumbnails.iter().enumerate() {
                            show_thumbnail(ui, index, thumbnail);
                        }
                    });
                }
                ui.add_space(12.0);
            }
            if !thread.preview.is_empty() {
                show_message(ui, "Assistant", &thread.preview);
            }
            if let Some(error) = &thread.error {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Agent Chat could not complete the action",
                );
                ui.collapsing("Error details", |ui| {
                    DiagnosticReportView::new(error).show(ui)
                });
            }
        });
}

fn show_composer(ui: &mut Ui, thread: &mut AgentChatThread) -> bool {
    if let Some(turn) = &thread.turn {
        if let Some(review) = &turn.review {
            let decision = Frame::NONE
                .fill(Color32::from_rgb(255, 249, 237))
                .stroke(Stroke::new(1.0, Color32::from_rgb(217, 183, 120)))
                .corner_radius(4)
                .inner_margin(8)
                .show(ui, |ui| review.show(ui))
                .inner;
            if let Some(approved) = decision {
                thread.decide(approved);
            }
        }
        let cancelled = thread
            .turn
            .as_ref()
            .is_some_and(|turn| turn.cancellation.is_cancelled());
        ui.horizontal(|ui| {
            if thread
                .turn
                .as_ref()
                .is_some_and(|turn| turn.review.is_none())
            {
                ui.spinner();
                ui.label(if cancelled {
                    "Stopping…"
                } else {
                    "Working…"
                });
            }
            if ui.add_enabled(!cancelled, Button::new("Stop")).clicked() {
                thread.cancel();
            }
        });
        return false;
    }

    let mut remove = None;
    if !thread.attachments.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (index, attachment) in thread.attachments.iter().enumerate() {
                ui.push_id(index, |ui| {
                    ui.vertical(|ui| {
                        show_thumbnail(ui, index, &attachment.thumbnail);
                        if ui.small_button("Remove").clicked() {
                            remove = Some(index);
                        }
                    });
                });
            }
        });
    }
    if let Some(index) = remove {
        thread.attachments.remove(index);
    }
    let draft_id = ui.make_persistent_id("agent-chat-draft");
    let keyboard_send = ui.memory(|memory| memory.has_focus(draft_id))
        && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
    ui.add(
        TextEdit::multiline(&mut thread.draft)
            .id(draft_id)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text("Message the model"),
    );
    let can_send = !thread.draft.trim().is_empty() || !thread.attachments.is_empty();
    ui.horizontal(|ui| {
        let can_attach =
            thread.supports_vision() && thread.attachments.len() < AgentChatThread::MAX_ATTACHMENTS;
        if ui
            .add_enabled(can_attach, Button::new("Paste image"))
            .clicked()
            && let Err(error) = thread.paste_image(ui.ctx())
        {
            thread.error = Some(capture_gui_failure(
                error,
                "Could not paste Agent Chat image",
            ));
        }
        let send = ui
            .add_enabled(can_send, Button::new("Send"))
            .on_hover_text("Ctrl+Enter or Command+Enter to send")
            .clicked();
        send || (keyboard_send && can_send)
    })
    .inner
}

fn show_message(ui: &mut Ui, label: &str, text: &str) {
    let heading = RichText::new(label).strong();
    ui.label(match label {
        "You" => heading.color(Color32::from_rgb(0, 94, 162)),
        "Tool" => heading.color(Color32::from_rgb(121, 77, 0)),
        _ => heading,
    });
    ui.add(Label::new(text).wrap().selectable(true));
}

fn show_thumbnail(ui: &mut Ui, index: usize, thumbnail: &TextureHandle) {
    ui.vertical(|ui| {
        ui.add(Image::new(thumbnail));
        ui.label(RichText::new(format!("Image {}", index + 1)).small());
    });
}

fn show_model_status(ui: &mut Ui, catalogue: &AgentChatModelCatalogue) {
    if catalogue.is_loading() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Loading installed models…");
        });
    } else if let Some(error) = &catalogue.error {
        ui.colored_label(
            ui.visuals().error_fg_color,
            "Could not load installed models",
        );
        ui.collapsing("Error details", |ui| {
            DiagnosticReportView::new(error).show(ui)
        });
    } else if catalogue.models.is_empty() {
        ui.label("No models installed on this Ollama server.");
    }
}

fn show_models(ui: &mut Ui, catalogue: &AgentChatModelCatalogue) {
    ui.heading("Installed models");
    if let Some(server) = &catalogue.server {
        ui.weak(server.to_string());
    }
    show_model_status(ui, catalogue);
    if catalogue.models.is_empty() {
        return;
    }
    ui.add_space(8.0);
    show_inventory_table(ui, |table| {
        table
            .column(Column::initial(180.0).clip(true))
            .column(Column::initial(112.0).clip(true))
            .column(Column::remainder().clip(true))
            .header(28.0, |mut header| {
                for label in ["Model", "Size", "Capabilities"] {
                    header.col(|ui| {
                        ui.strong(label);
                    });
                }
            })
            .body(|body| {
                body.rows(28.0, catalogue.models.len(), |mut row| {
                    let model = &catalogue.models[row.index()];
                    row.col(|ui| {
                        ui.add(Label::new(model.name.as_str()).truncate());
                    });
                    row.col(|ui| {
                        ui.label(format!("{:.1} MiB", model.size as f64 / 1_048_576.0));
                    });
                    row.col(|ui| {
                        let mut description = capabilities(model);
                        if model.remote_model.is_some() || model.remote_host.is_some() {
                            description.push_str(" · Remote");
                        }
                        ui.add(Label::new(&description).truncate())
                            .on_hover_text(description);
                    });
                });
            });
    });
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

fn can_start_chat(model: &OllamaModel) -> bool {
    model.remote_model.is_none()
        && model.remote_host.is_none()
        && (model.capabilities.is_empty()
            || model
                .capabilities
                .contains(&OllamaModelCapability::Completion))
}

fn show_tools(ui: &mut Ui, rules: &mut AgentApprovalPolicy) {
    ui.heading("Approvals");
    ui.weak("Changes apply to future turns in this window.");
    ui.add_space(8.0);
    let commands = match AgentShellCommand::catalogue() {
        Ok(commands) => commands,
        Err(error) => {
            ui.label(format!("Could not load agent commands: {error:#}"));
            return;
        }
    };
    show_inventory_table(ui, |table| {
        table
            .column(Column::initial(180.0).clip(true))
            .column(Column::initial(135.0).clip(true))
            .column(Column::remainder().clip(true))
            .header(28.0, |mut header| {
                for label in ["Operation", "Gate", "Decision"] {
                    header.col(|ui| {
                        ui.strong(label);
                    });
                }
            })
            .body(|mut body| {
                for command in std::iter::once(None).chain(commands.iter().map(Some)) {
                    let (operation, gate, rule) = match command {
                        None => (
                            AgentChatToolHandler::NAME.to_owned(),
                            "Ollama tool",
                            Some(&mut rules.shell_tool),
                        ),
                        Some(command) => (
                            command.display_name(),
                            "Parsed command",
                            rules.command_mut(command),
                        ),
                    };
                    body.row(34.0, |mut row| {
                        row.col(|ui| {
                            let row = ui
                                .add(Label::new(RichText::new(&operation).monospace()).truncate());
                            if let Some(command) = command {
                                row.on_hover_text(&command.description);
                            }
                        });
                        row.col(|ui| {
                            ui.label(gate);
                        });
                        row.col(|ui| {
                            if let Some(rule) = rule {
                                ComboBox::from_id_salt(&operation)
                                    .selected_text(rule.label())
                                    .show_ui(ui, |ui| {
                                        for choice in AgentApprovalRule::ALL {
                                            ui.selectable_value(rule, choice, choice.label());
                                        }
                                    });
                            } else {
                                ui.label("Always ask");
                            }
                        });
                    });
                }
            });
    });
}

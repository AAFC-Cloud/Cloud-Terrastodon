use super::agent_chat::AgentChat;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_shell::AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use teamy_tracing::gui::DiagnosticReportView;

pub(super) fn show_system_prompt(ui: &mut Ui, chat: &mut AgentChat, tab: PortalTabId) {
    ui.heading("System prompt");
    let store = chat.approval_store().chats();
    let inventory = ui.make_persistent_id("prompt-chat-list");
    let rows = if let Some((at, rows)) = ui.data(|d| {
        d.get_temp::<(
            std::time::Instant,
            Vec<cloud_terrastodon_shell::agent_chat::ChatStatus>,
        )>(inventory)
    }) && at.elapsed() < std::time::Duration::from_millis(500)
    {
        rows
    } else {
        let rows = match store.list() {
            Ok(rows) => rows,
            Err(e) => {
                ui.label(format!("{e:#}"));
                return;
            }
        };
        ui.data_mut(|d| d.insert_temp(inventory, (std::time::Instant::now(), rows.clone())));
        rows
    };
    let view_id = ui.make_persistent_id("system-prompt-rendered");
    let mut rendered = !rows.is_empty()
        && ui
            .data(|data| data.get_temp::<bool>(view_id))
            .unwrap_or_default();
    ui.horizontal(|ui| {
        ui.selectable_value(&mut rendered, false, "Template");
        ui.add_enabled_ui(!rows.is_empty(), |ui| {
            ui.selectable_value(&mut rendered, true, "Rendered");
        })
        .response
        .on_disabled_hover_text("Create a thread to preview its rendered prompt");
    });
    ui.data_mut(|data| data.insert_temp(view_id, rendered));

    if rendered && let Some(index) = choose_thread(ui, chat, tab, &rows) {
        if chat.rules.is_none() && chat.rules_error.is_none() {
            chat.reload_approvals();
        }
        let thread = &rows[index];
        let key = ui.make_persistent_id(("prompt-text", thread.chat_id, thread.revision));
        let prompt = if let Some(text) = ui.data(|d| d.get_temp::<String>(key)) {
            text
        } else {
            let text = match store.snapshot(thread.chat_id) {
                Ok(chat) => chat.model_system_prompt(),
                Err(e) => {
                    ui.label(format!("{e:#}"));
                    return;
                }
            };
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
            text
        };
        if ui.button("Copy prompt").clicked() {
            ui.ctx().copy_text(prompt.clone());
        }
        ui.separator();
        ScrollArea::vertical()
            .id_salt(("rendered-prompt", thread.chat_id))
            .show(ui, |ui| show_prompt_text(ui, &prompt));
        return;
    }

    show_prompt_template(ui, chat);
}

fn show_prompt_template(ui: &mut Ui, chat: &mut AgentChat) {
    ui.label("Changes apply to new threads. Thread details are added when the prompt is rendered.");
    let store = chat.approval_store().prompt_store();
    if let Some(mut draft) = chat.prompt_draft.take() {
        let mut keep_editing = true;
        ui.horizontal(|ui| {
            if ui.button("Save prompt").clicked() {
                match store.save(&draft) {
                    Ok(()) => {
                        keep_editing = false;
                        chat.prompt_error = None;
                    }
                    Err(error) => {
                        chat.prompt_error = Some(capture_gui_failure(
                            error,
                            "Could not save the system prompt",
                        ));
                    }
                }
            }
            if ui.button("Discard changes").clicked() {
                keep_editing = false;
                chat.prompt_error = None;
            }
            if ui
                .add_enabled(
                    draft != AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE,
                    Button::new("Load built-in default"),
                )
                .on_hover_text("Replace the draft with the current built-in system prompt template")
                .clicked()
            {
                draft = AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE.to_owned();
            }
            if ui.button("Copy prompt").clicked() {
                ui.ctx().copy_text(draft.clone());
            }
        });
        if keep_editing {
            if let Some(error) = &chat.prompt_error {
                ui.collapsing("System prompt could not be saved", |ui| {
                    DiagnosticReportView::new(error).show(ui);
                });
            }
            ui.separator();
            ScrollArea::vertical()
                .id_salt("edit-prompt-template")
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut draft)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(12),
                    );
                });
            chat.prompt_draft = Some(draft);
        } else {
            ui.ctx().request_repaint();
        }
        return;
    }

    let prompt = match store.load() {
        Ok(prompt) => prompt,
        Err(error) => {
            ui.label(format!("{error:#}"));
            return;
        }
    };
    ui.horizontal(|ui| {
        if ui.button("Edit prompt").clicked() {
            chat.prompt_draft = Some(prompt.clone());
        }
        if prompt != AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE
            && ui
                .button("Reset to default")
                .on_hover_text("Save the current built-in system prompt template for new threads")
                .clicked()
        {
            match store.save(AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE) {
                Ok(()) => {
                    chat.prompt_error = None;
                    ui.ctx().request_repaint();
                }
                Err(error) => {
                    chat.prompt_error = Some(capture_gui_failure(
                        error,
                        "Could not reset the system prompt",
                    ));
                }
            }
        }
        if ui.button("Copy prompt").clicked() {
            ui.ctx().copy_text(prompt.clone());
        }
    });
    if let Some(error) = &chat.prompt_error {
        ui.collapsing("System prompt could not be saved", |ui| {
            DiagnosticReportView::new(error).show(ui);
        });
    }
    ui.separator();
    ScrollArea::vertical()
        .id_salt("prompt-template")
        .show(ui, |ui| show_prompt_text(ui, &prompt));
}

fn show_prompt_text(ui: &mut Ui, prompt: &str) {
    ui.add(
        Label::new(RichText::new(prompt).monospace())
            .wrap()
            .selectable(true),
    );
}

fn choose_thread(
    ui: &mut Ui,
    chat: &mut AgentChat,
    tab: PortalTabId,
    rows: &[cloud_terrastodon_shell::agent_chat::ChatStatus],
) -> Option<usize> {
    let selected = chat
        .selected
        .get(&tab)
        .and_then(|id| rows.iter().position(|row| row.chat_id == *id))
        .or_else(|| rows.len().checked_sub(1))?;
    let mut choice = selected;
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Thread");
        ComboBox::from_id_salt("system-prompt-thread")
            .selected_text(&rows[selected].title)
            .truncate()
            .show_ui(ui, |ui| {
                for (index, thread) in rows.iter().enumerate().rev() {
                    ui.selectable_value(&mut choice, index, &thread.title)
                        .on_hover_text(thread.chat_id.to_string());
                }
            })
            .response
            .labelled_by(label.id);
    });
    if choice != selected {
        chat.selected.insert(tab, rows[choice].chat_id);
    }
    Some(choice)
}

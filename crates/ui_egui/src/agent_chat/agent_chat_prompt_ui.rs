use super::agent_chat_state::AgentChat;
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
    let inventory = match super::durable_chat::load_inventory(ui, store.clone()) {
        Ok(Some(inventory)) => inventory,
        Ok(None) => return,
        Err(error) => {
            ui.label(format!("{error:#}"));
            return;
        }
    };
    let rows = &inventory.rows;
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

    if rendered && let Some(index) = choose_thread(ui, chat, tab, rows) {
        let thread = &rows[index];
        let id = thread.chat_id;
        let key = ui.make_persistent_id(("prompt-text", id));
        let prompt = match crate::background_load::load(
            ui,
            key,
            thread.revision,
            std::time::Duration::MAX,
            move |_| {
                Ok(std::sync::Arc::new(
                    store.shared_snapshot(id)?.model_system_prompt(),
                ))
            },
        ) {
            Ok(Some(text)) => text,
            Ok(None) => return,
            Err(e) => {
                ui.label(e.to_string());
                return;
            }
        };
        if ui.button("Copy prompt").clicked() {
            ui.ctx().copy_text(prompt.as_ref().clone());
        }
        ui.separator();
        ScrollArea::vertical()
            .id_salt(("rendered-prompt", thread.chat_id))
            .show(ui, |ui| show_prompt_text(ui, &prompt));
        return;
    }

    show_prompt_template(ui, chat, chat.approval_store().prompt_store());
}

fn show_prompt_template(
    ui: &mut Ui,
    chat: &mut AgentChat,
    store: cloud_terrastodon_shell::AgentPromptStore,
) {
    ui.label("Changes apply to new threads. Thread details are added when the prompt is rendered.");

    if let Some(result) = crate::background_load::receive(&mut chat.prompt_job) {
        match result {
            Ok(prompt) => {
                chat.prompt = Some(prompt);
                chat.prompt_draft = None;
                chat.prompt_error = None;
            }
            Err(error) => {
                chat.prompt_error = Some(capture_gui_failure(
                    error,
                    "Could not load or save the system prompt",
                ))
            }
        }
    }
    if chat.prompt_job.is_some() {
        ui.spinner();
        return;
    }
    if let Some(mut draft) = chat.prompt_draft.take() {
        let mut keep_editing = true;
        ui.horizontal(|ui| {
            if ui.button("Save prompt").clicked() {
                let text = draft.clone();
                chat.prompt_job = Some(crate::background_load::launch(ui, move || {
                    store.save(&text)?;
                    store.load()
                }));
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

    let Some(prompt) = chat.prompt.as_ref() else {
        if let Some(error) = &chat.prompt_error {
            DiagnosticReportView::new(error).show(ui);
            if !ui.button("Retry").clicked() {
                return;
            }
        }
        chat.prompt_job = Some(crate::background_load::launch(ui, move || store.load()));
        ui.spinner();
        return;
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
            chat.prompt_job = Some(crate::background_load::launch(ui, move || {
                store.save(AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE)?;
                store.load()
            }));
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
        .show(ui, |ui| show_prompt_text(ui, prompt));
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

#[tokio::test]
async fn template_idle_frames_reuse_loaded_prompt() -> eyre::Result<()> {
    use cloud_terrastodon_shell::AgentPromptStore;
    let dir = tempfile::tempdir()?;
    let store = AgentPromptStore::new(dir.path().into());
    store.save("Temporary prompt")?;
    let mut chat = AgentChat::default();
    let ctx = eframe::egui::Context::default();
    let frame = |state: &mut AgentChat| {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            show_prompt_template(ui, state, store.clone())
        });
        output.textures_delta.clear();
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while chat.prompt.is_none() {
            frame(&mut chat);
            tokio::task::yield_now().await;
        }
    })
    .await?;
    store.save("Changed externally")?;
    for _ in 0..6 {
        frame(&mut chat);
        assert_eq!(chat.prompt.as_deref(), Some("Temporary prompt"));
        assert!(chat.prompt_job.is_none());
    }
    Ok(())
}

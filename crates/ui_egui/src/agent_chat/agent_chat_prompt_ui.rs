use super::agent_chat_state::AgentChat;
use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_shell::AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE;
use cloud_terrastodon_shell::BUILT_IN_SYSTEM_PROMPT_UPDATED_AT;
use cloud_terrastodon_shell::SystemPromptSelection;
use eframe::egui::ComboBox;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use teamy_tracing::gui::DiagnosticReportView;

pub(super) fn show_system_prompt(ui: &mut Ui, app: &mut MyApp) {
    ui.heading("System prompt");
    let store = app.agent_chat.approval_store().chats();
    let inventory = match super::durable_chat::load_inventory(ui, app, store.clone()) {
        Ok(Some(inventory)) => inventory,
        Ok(None) => return,
        Err(error) => {
            ui.label(format!("{error:#}"));
            return;
        }
    };
    let chat = &mut app.agent_chat;
    let tab = app.tabs.active_id();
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
    let Some(prompt) = chat.prompt.as_ref() else {
        if let Some(e) = &chat.prompt_error {
            DiagnosticReportView::new(e).show(ui);
            if !ui.button("Retry").clicked() {
                return;
            }
        }
        chat.prompt_job = Some(crate::background_load::launch(ui, move || {
            store.selection()
        }));
        ui.spinner();
        return;
    };
    if let Some(e) = &chat.prompt_error {
        DiagnosticReportView::new(e).show(ui);
    }
    let draft = chat
        .prompt_draft
        .get_or_insert_with(|| prompt.text().to_owned());
    ui.columns(2, |columns| {
        let left = &mut columns[0];
        left.heading(format!("Built-in · {BUILT_IN_SYSTEM_PROMPT_UPDATED_AT}"));
        ScrollArea::vertical().id_salt("builtin").show(left, |ui| {
            show_prompt_text(ui, AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE)
        });
        let ui = &mut columns[1];
        ui.heading("User prompt");
        match prompt {
            SystemPromptSelection::BuiltInDefault => {
                ui.label("Using built-in default");
            }
            SystemPromptSelection::Customized { updated_at, .. } => {
                ui.label(format!("Customized · {updated_at}"));
                if prompt.built_in_newer() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        "Built-in prompt updated. Review changes before saving.",
                    );
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            let save = ui.button("Save prompt").clicked();
            if ui.button("Discard changes").clicked() {
                *draft = prompt.text().to_owned();
            }
            let reset = ui.button("Reset to built-in default").clicked();
            if ui.button("Copy prompt").clicked() {
                ui.ctx().copy_text(draft.clone());
            }
            if save || reset {
                let text = if reset {
                    AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE.to_owned()
                } else {
                    draft.clone()
                };
                chat.prompt_job = Some(crate::background_load::launch(ui, move || {
                    store.save(&text)?;
                    store.selection()
                }));
            }
        });
        ScrollArea::vertical().id_salt("user").show(ui, |ui| {
            ui.add(
                TextEdit::multiline(draft)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(16),
            );
        });
    });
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
    std::fs::write(dir.path().join("system-prompt.txt"), "Temporary prompt")?;
    let mut chat = AgentChat::default();
    let ctx = eframe::egui::Context::default();
    ctx.enable_accesskit();
    let frame = |state: &mut AgentChat| {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            show_prompt_template(ui, state, store.clone())
        });
        output.textures_delta.clear();
        output
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .any(|(_, node)| {
                node.label()
                    .or(node.value())
                    .is_some_and(|s| s.contains("Built-in prompt updated"))
            })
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
        assert!(frame(&mut chat));
        assert_eq!(
            chat.prompt.as_ref().map(SystemPromptSelection::text),
            Some("Temporary prompt")
        );
        assert!(
            chat.prompt
                .as_ref()
                .is_some_and(SystemPromptSelection::built_in_newer)
        );
        assert!(chat.prompt_job.is_none());
    }
    Ok(())
}

use super::agent_chat_thread::AgentChatThread;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Modal;
use eframe::egui::TextEdit;
use eframe::egui::Ui;

pub(super) fn show_thread_options(ui: &mut Ui, thread: &mut AgentChatThread) {
    let thread_id = thread.id().to_string();
    let id = ui.make_persistent_id(("chat-options", &thread_id));
    let rename_id = id.with("rename");
    let mut focus_rename = false;
    ui.menu_button("Chat options", |ui| {
        if ui.button("Rename chat").clicked() {
            ui.data_mut(|data| data.insert_temp(rename_id, thread.title.clone()));
            focus_rename = true;
            ui.close();
        }
        let mut selection_mode = thread.selection_mode;
        if ui
            .checkbox(&mut selection_mode, "Select messages to copy")
            .on_hover_text(
                "Show checkboxes beside messages so you can Shift-click a range and copy only those messages.",
            )
            .changed()
        {
            thread.set_selection_mode(selection_mode);
            ui.close();
        }
        if ui
            .button("Copy thread ID")
            .on_hover_text(format!(
                "{thread_id}\nct agent thread rename {thread_id} \"New title\""
            ))
            .clicked()
        {
            ui.ctx().copy_text(thread_id);
            ui.close();
        }
    });
    show_rename_modal(ui, thread, rename_id, focus_rename);
}

fn show_rename_modal(ui: &Ui, thread: &mut AgentChatThread, id: Id, focus_title: bool) {
    let Some(mut draft) = ui.data(|data| data.get_temp::<String>(id)) else {
        return;
    };
    let error_id = id.with("error");
    let mut error = ui.data(|data| data.get_temp::<String>(error_id));
    let modal = Modal::new(id).show(ui.ctx(), |ui| {
        let width = (ui.ctx().content_rect().width() - 44.0).clamp(160.0, 350.0);
        ui.set_width(width);
        ui.heading("Rename chat");
        let label = ui.label("Title");
        let input = ui
            .add(TextEdit::singleline(&mut draft).desired_width(width))
            .labelled_by(label.id);
        if focus_title {
            input.request_focus();
        }
        if input.changed() {
            error = None;
        }
        if let Some(message) = &error {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        let can_save = !draft.trim().is_empty();
        let enter = input.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            if (ui.add_enabled(can_save, Button::new("Save")).clicked() || enter) && can_save {
                match thread.rename(draft.clone()) {
                    Ok(()) => ui.close(),
                    Err(failure) => error = Some(format!("{failure:#}")),
                }
            }
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
    });
    if modal.should_close() {
        ui.data_mut(|data| {
            data.remove::<String>(id);
            data.remove::<String>(error_id);
        });
    } else {
        ui.data_mut(|data| {
            data.insert_temp(id, draft);
            if let Some(error) = error {
                data.insert_temp(error_id, error);
            } else {
                data.remove::<String>(error_id);
            }
        });
    }
}

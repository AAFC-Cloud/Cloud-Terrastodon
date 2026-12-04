use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_thread::AgentChatThread;
use crate::capture_gui_failure::capture_gui_failure;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Event;
use eframe::egui::Frame;
use eframe::egui::Image;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Layout;
use eframe::egui::Modifiers;
use eframe::egui::RichText;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextureHandle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

pub(super) fn show_composer(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    scope: &CancellationScope,
) -> bool {
    if let Some(turn) = &thread.turn {
        if let Some(review) = &turn.review {
            let result = review
                .tool_result_index
                .and_then(|index| thread.tool_result(index));
            let decision = Frame::NONE
                .fill(Color32::from_rgb(255, 249, 237))
                .stroke(Stroke::new(1.0, Color32::from_rgb(217, 183, 120)))
                .corner_radius(4)
                .inner_margin(8)
                .show(ui, |ui| review.show(ui, result, scope))
                .inner;
            if let Some(decision) = decision {
                thread.decide(decision);
            }
        }
        let cancelled = thread
            .turn
            .as_ref()
            .is_some_and(|turn| turn.cancellation.is_cancelled());
        ui.horizontal(|ui| {
            if !thread.needs_review() {
                ui.spinner();
                ui.label(if cancelled {
                    "Stopping…"
                } else {
                    "Working…"
                });
            }
            if ui
                .add_enabled(!cancelled, Button::new("Stop").frame_when_inactive(false))
                .clicked()
            {
                thread.cancel();
            }
        });
        return false;
    }

    let draft_id = ui.make_persistent_id("agent-chat-draft");
    let keyboard_send = ui.memory(|memory| memory.has_focus(draft_id))
        && ui.input_mut(|input| {
            let before = input.events.len();
            input.events.retain(|event| {
                !matches!(
                    event,
                    Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                        ..
                    }
                )
            });
            input.events.len() != before
        });

    Frame::NONE
        .stroke(ui.visuals().widgets.inactive.bg_stroke)
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            let mut remove = None;
            if !thread.attachments.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (index, attachment) in thread.attachments.iter().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.vertical(|ui| {
                                show_thumbnail(ui, index, &attachment.thumbnail);
                                if ui
                                    .add(Button::new("Remove").frame_when_inactive(false))
                                    .clicked()
                                {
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
            ui.add(
                TextEdit::multiline(&mut thread.draft)
                    .id(draft_id)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .frame(Frame::NONE)
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                    .hint_text("Message the model"),
            );
            if AgentChatAttachment::take_paste_shortcut(ui, draft_id) {
                let available = AgentChatThread::MAX_ATTACHMENTS - thread.attachments.len();
                match AgentChatAttachment::from_clipboard(ui.ctx(), available).and_then(|images| {
                    if !images.is_empty() {
                        eyre::ensure!(
                            thread.supports_vision(),
                            "this model does not advertise vision"
                        );
                        thread.attachments.extend(images);
                    }
                    Ok(())
                }) {
                    Ok(()) => {}
                    Err(error) => thread.record_error(capture_gui_failure(
                        error,
                        "Could not paste Agent Chat image",
                    )),
                }
            }
            let can_send = !thread.draft.trim().is_empty() || !thread.attachments.is_empty();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let fill = if can_send {
                    Color32::from_rgb(0, 103, 184)
                } else {
                    ui.visuals().widgets.inactive.bg_fill
                };
                let text_color = if can_send {
                    Color32::WHITE
                } else {
                    ui.visuals().weak_text_color()
                };
                let send = ui
                    .add_enabled(
                        can_send,
                        Button::new(RichText::new("Send").strong().color(text_color))
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(6)
                            .min_size(Vec2::new(68.0, 28.0)),
                    )
                    .on_hover_text("Enter to send · Shift+Enter for a new line")
                    .clicked();
                can_send && (send || keyboard_send)
            })
            .inner
        })
        .inner
}

pub(super) fn attach_dropped_images(ui: &Ui, thread: &mut AgentChatThread, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let result = (|| {
        eyre::ensure!(
            thread.supports_vision(),
            "this model does not advertise vision"
        );
        for path in paths {
            eyre::ensure!(
                thread.attachments.len() < AgentChatThread::MAX_ATTACHMENTS,
                "at most four images may be attached to each message"
            );
            thread
                .attachments
                .push(AgentChatAttachment::from_file(ui.ctx(), &path)?);
        }
        Ok(())
    })();
    if let Err(error) = result {
        thread.record_error(capture_gui_failure(
            error,
            "Could not attach Agent Chat image",
        ));
    }
}

pub(super) fn show_thumbnail(ui: &mut Ui, index: usize, thumbnail: &TextureHandle) {
    ui.vertical(|ui| {
        ui.add(Image::new(thumbnail));
        ui.label(RichText::new(format!("Image {}", index + 1)).small());
    });
}

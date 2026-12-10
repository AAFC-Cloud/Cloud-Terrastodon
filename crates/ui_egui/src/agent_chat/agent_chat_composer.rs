use super::agent_chat_approval_mode::AgentChatApprovalMode;
use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_thread::AgentChatThread;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::CursorIcon;
use eframe::egui::Event;
use eframe::egui::Frame;
use eframe::egui::Image;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Layout;
use eframe::egui::Modifiers;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextureHandle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use jiff::Timestamp;
use std::path::PathBuf;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use teamy_tracing::gui::escape_display;

pub(super) fn show_composer(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    scope: &CancellationScope,
    navigation: &mut Option<PortalTabOpen>,
    refinement: &mut Option<AgentChatRuleRefinement>,
) -> bool {
    if let Some(turn) = &mut thread.turn {
        if let Some(review) = &mut turn.review {
            let result = review.tool_result_index.and_then(|index| {
                thread
                    .entries
                    .iter()
                    .rev()
                    .filter_map(|entry| entry.tool_result.as_ref())
                    .find(|result| result.index == index)
            });
            let reply = Frame::NONE
                .fill(Color32::from_rgb(255, 249, 237))
                .stroke(Stroke::new(1.0, Color32::from_rgb(217, 183, 120)))
                .corner_radius(4)
                .inner_margin(8)
                .show(ui, |ui| {
                    review.show(ui, result, scope, navigation, refinement)
                })
                .inner;
            if let Some(reply) = reply {
                thread.decide(reply);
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

    let focused = ui.memory(|memory| memory.has_focus(draft_id));
    let border = if focused {
        ui.visuals().selection.stroke
    } else {
        ui.visuals().widgets.inactive.bg_stroke
    };
    let mut edit_response = None;
    let mut toolbar_rect = Rect::NOTHING;
    let mut attachment_interacted = false;

    let frame = Frame::NONE
        .stroke(border)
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
                                let button = ui
                                    .add(Button::new("Remove").frame_when_inactive(false));
                                attachment_interacted |=
                                    button.hovered() || button.is_pointer_button_down_on();
                                if button.clicked() {
                                    remove = Some(index);
                                }
                            });
                        });
                    }
                });
            }
            if let Some(index) = remove {
                thread.attachments.remove(index);
                if thread.draft.is_empty() && thread.attachments.is_empty() {
                    thread.draft_started_at = None;
                }
            }
            let min_edit_height = (ui.available_height() - 40.0).max(54.0);
            let edit = ui.add(
                TextEdit::multiline(&mut thread.draft)
                    .id(draft_id)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .min_size(Vec2::new(ui.available_width(), min_edit_height))
                    .frame(Frame::NONE)
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                    .hint_text("Message the model"),
            );
            if edit.changed() {
                if thread.draft.is_empty() && thread.attachments.is_empty() {
                    thread.draft_started_at = None;
                } else {
                    thread.draft_started_at.get_or_insert_with(Instant::now);
                }
            }
            edit_response = Some(edit);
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
            let toolbar = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                ComboBox::from_id_salt("agent-chat-approval-mode")
                    .selected_text(format!("Approvals · {}", thread.approval_mode.label()))
                    .show_ui(ui, |ui| {
                        for mode in AgentChatApprovalMode::ALL {
                            ui.selectable_value(&mut thread.approval_mode, mode, mode.label())
                                .on_hover_text(mode.description());
                        }
                    })
                    .response
                    .on_hover_text(thread.approval_mode.description());
                show_active_permits(ui, thread);
                can_send && (send || keyboard_send)
            });
            toolbar_rect = toolbar.response.rect;
            toolbar.inner
        });

    if let Some(edit) = edit_response {
        let input_area = Rect::from_min_max(
            frame.response.rect.min,
            Pos2::new(frame.response.rect.max.x, toolbar_rect.min.y),
        );
        if !attachment_interacted && ui.rect_contains_pointer(input_area) {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
            if !edit.has_focus() && ui.input(|input| input.pointer.primary_pressed()) {
                edit.request_focus();
            }
        }
    }

    frame.inner
}

fn show_active_permits(ui: &mut Ui, thread: &mut AgentChatThread) {
    let now = Timestamp::now();
    let scope_context =
        OperationAuthorizationScopeContext::default().with_thread_id(thread.id().to_string());
    let permits = match thread
        .decision_log
        .active_permits_for_scope(&scope_context, now)
    {
        Ok(permits) if permits.is_empty() => return,
        Ok(permits) => permits,
        Err(error) => {
            ui.weak(format!("{error:#}"));
            return;
        }
    };
    let mut revoke = None;
    ui.menu_button(format!("Active permits · {}", permits.len()), |ui| {
        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            for (index, (permit, uses)) in permits.iter().enumerate() {
                ui.push_id(index, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let short_op = permit
                            .operation
                            .rsplit("::")
                            .next()
                            .unwrap_or(permit.operation.as_str());
                        let scope_label = match &permit.scope {
                            OperationAuthorizationScope::Global => "Global",
                            OperationAuthorizationScope::Thread(_) => "This thread",
                            OperationAuthorizationScope::Turn(_) => "This turn",
                            OperationAuthorizationScope::ToolCall(_) => "Tool call",
                        };
                        let mut summary = format!("{short_op} · {scope_label}");
                        if let Some(limit) = permit.max_uses {
                            summary.push_str(&format!(" · {uses}/{limit} used"));
                        }
                        if let Ok(Some(expiry)) = permit.expires_at() {
                            summary.push_str(&format!(" · until {}", expiry.strftime("%H:%M UTC")));
                        }
                        ui.label(escape_display(&summary))
                            .on_hover_text(escape_display(&permit.operation));
                        if ui.button("Revoke").clicked() {
                            revoke = Some(permit.permit_id);
                        }
                    });
                });
            }
        });
    })
    .response
    .on_hover_text("Inspect or revoke active permits covering this thread");
    if let Some(permit_id) = revoke
        && let Err(error) = thread.decision_log.revoke_permit(
            permit_id,
            Timestamp::now(),
            Some("Revoked from Agent Chat composer".to_owned()),
        )
    {
        thread.record_error(capture_gui_failure(
            error,
            "Could not revoke authorization permit",
        ));
    }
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

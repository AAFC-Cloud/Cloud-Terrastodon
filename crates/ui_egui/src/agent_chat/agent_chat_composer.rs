use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_thread::AgentChatThread;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::CommandProfile;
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
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::Panel;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::TextureHandle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::scroll_area::DragScroll;
use eframe::egui::scroll_area::ScrollSource;
use jiff::Timestamp;
use std::path::PathBuf;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use teamy_tracing::gui::escape_display;

const COMPOSER_PANEL_VERTICAL_MARGIN: f32 = 16.0;
const COMPOSER_STROKE_HEADROOM: f32 = 2.0;
const COMPOSER_TOOLBAR_RESERVED_HEIGHT: f32 = 40.0;

pub(super) fn show_composer_panel(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    scope: &CancellationScope,
    navigation: &mut Option<PortalTabOpen>,
    refinement: &mut Option<AgentChatRuleRefinement>,
    scrollbar_gutter: Margin,
) -> bool {
    let pane_height = ui.available_height();
    let panel_id = ui.make_persistent_id("agent-chat-composer");
    if thread.turn.is_some() {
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
        let review_height: f32 = if deferred_permit_review_pending {
            440.0
        } else if result_review_pending {
            372.0
        } else if approval_pending {
            226.0
        } else {
            46.0
        };
        return Panel::bottom(panel_id)
            .exact_size(review_height.min(pane_height * 0.72))
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(0, 8)))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("agent-chat-composer-content")
                    .scroll_source(ScrollSource {
                        scroll_bar: true,
                        drag: DragScroll::Never,
                        mouse_wheel: true,
                    })
                    .content_margin(scrollbar_gutter)
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        show_composer_with_limit(
                            ui,
                            thread,
                            scope,
                            navigation,
                            refinement,
                            review_height,
                        )
                        .0
                    })
                    .inner
            })
            .inner;
    }

    let max_panel_height = (pane_height * 0.50)
        .clamp(150.0, 420.0)
        .min((pane_height * 0.72).max(96.0));
    let min_panel_height = if thread.attachments.is_empty() {
        126.0_f32
    } else {
        220.0_f32
    }
    .min(max_panel_height);
    let measured_height_id = panel_id.with(("measured-card-height", thread.id()));
    let previous_panel_height = ui
        .data(|data| data.get_temp::<f32>(measured_height_id))
        .map_or(min_panel_height, |card_height| {
            (card_height + COMPOSER_PANEL_VERTICAL_MARGIN + COMPOSER_STROKE_HEADROOM)
                .clamp(min_panel_height, max_panel_height)
        });
    let max_composer_height = (max_panel_height - COMPOSER_PANEL_VERTICAL_MARGIN).max(80.0);
    let (send, measured_card_height) = Panel::bottom(panel_id)
        .exact_size(previous_panel_height)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::NONE.inner_margin(Margin {
            left: 0,
            right: scrollbar_gutter.right,
            top: 8,
            bottom: 8,
        }))
        .show(ui, |ui| {
            show_composer_with_limit(
                ui,
                thread,
                scope,
                navigation,
                refinement,
                max_composer_height,
            )
        })
        .inner;
    let next_panel_height =
        (measured_card_height + COMPOSER_PANEL_VERTICAL_MARGIN + COMPOSER_STROKE_HEADROOM)
            .clamp(min_panel_height, max_panel_height);
    ui.data_mut(|data| {
        data.insert_temp(measured_height_id, measured_card_height);
    });
    if (next_panel_height - previous_panel_height).abs() > 0.5 {
        ui.ctx().request_repaint();
    }
    send
}

#[cfg(test)]
pub(super) fn show_composer(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    scope: &CancellationScope,
    navigation: &mut Option<PortalTabOpen>,
    refinement: &mut Option<AgentChatRuleRefinement>,
) -> bool {
    let max_height = ui.available_height().max(120.0);
    show_composer_with_limit(ui, thread, scope, navigation, refinement, max_height).0
}

fn show_composer_with_limit(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    scope: &CancellationScope,
    navigation: &mut Option<PortalTabOpen>,
    refinement: &mut Option<AgentChatRuleRefinement>,
    max_composer_height: f32,
) -> (bool, f32) {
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
        return (false, 0.0);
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

    let stroke_width = ui
        .visuals()
        .selection
        .stroke
        .width
        .max(ui.visuals().widgets.noninteractive.bg_stroke.width);
    let mut prepared = Frame::NONE
        .inner_margin(Margin::ZERO)
        .corner_radius(10)
        .stroke(Stroke::new(
            stroke_width,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ))
        .begin(ui);
    let item_spacing_y = prepared.content_ui.spacing().item_spacing.y;
    prepared.content_ui.spacing_mut().item_spacing.y = 0.0;
    let edit_response;
    let toolbar_rect;
    let mut attachment_interacted = false;
    let desired_card_height;
    let scrollbar_strip;

    let send = {
        let ui = &mut prepared.content_ui;
        let mut remove = None;
        let attachments_height = if !thread.attachments.is_empty() {
            Frame::NONE
                .inner_margin(Margin {
                    left: 10,
                    right: 10,
                    top: 10,
                    bottom: 4,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = item_spacing_y;
                    ui.horizontal_wrapped(|ui| {
                        for (index, attachment) in thread.attachments.iter().enumerate() {
                            ui.push_id(index, |ui| {
                                ui.vertical(|ui| {
                                    show_thumbnail(ui, index, &attachment.thumbnail);
                                    let button =
                                        ui.add(Button::new("Remove").frame_when_inactive(false));
                                    attachment_interacted |= button.hovered()
                                        || button.is_pointer_button_down_on()
                                        || button.clicked();
                                    if button.clicked() {
                                        remove = Some(index);
                                    }
                                });
                            });
                        }
                    });
                })
                .response
                .rect
                .height()
        } else {
            0.0
        };
        if let Some(index) = remove {
            thread.attachments.remove(index);
            if thread.draft.is_empty() && thread.attachments.is_empty() {
                thread.draft_started_at = None;
            }
        }
        let edit_margin = Margin {
            left: 12,
            right: 12,
            top: if thread.attachments.is_empty() { 10 } else { 4 },
            bottom: 6,
        };
        let base_min_edit_height = 54.0 + edit_margin.sum().y;
        let single_row_height =
            (ui.text_style_height(&TextStyle::Body) + edit_margin.sum().y).max(34.0);
        let max_edit_height =
            (max_composer_height - attachments_height - COMPOSER_TOOLBAR_RESERVED_HEIGHT)
                .max(single_row_height);
        let min_edit_height = base_min_edit_height.min(max_edit_height);
        let edit_scroll = ScrollArea::vertical()
            .id_salt("agent-chat-draft-scroll")
            .scroll_source(ScrollSource {
                scroll_bar: true,
                drag: DragScroll::Never,
                mouse_wheel: true,
            })
            .max_height(max_edit_height)
            .min_scrolled_height(0.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut thread.draft)
                        .id(draft_id)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .min_size(Vec2::new(ui.available_width(), min_edit_height))
                        .margin(edit_margin)
                        .frame(Frame::NONE.inner_margin(edit_margin))
                        .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                        .hint_text("Message the model"),
                )
            });
        let edit = edit_scroll.inner;
        let desired_edit_height = edit_scroll.content_size.y.max(base_min_edit_height);
        let edit_is_scrollable =
            edit_scroll.content_size.y > edit_scroll.inner_rect.height().ceil();
        scrollbar_strip = if edit_is_scrollable {
            let scroll = ui.spacing().scroll;
            scroll
                .allocated_width()
                .max(scroll.bar_width + scroll.bar_outer_margin + scroll.bar_inner_margin)
        } else {
            0.0
        };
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
        let toolbar = Frame::NONE
            .inner_margin(Margin {
                left: 10,
                right: 10,
                top: 0,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = item_spacing_y;
                let row_height = ui.spacing().interact_size.y.max(28.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), row_height),
                    Layout::right_to_left(Align::Center),
                    |ui| {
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
                        let current_profile = thread.resolved_profile();
                        let available_profiles = CommandProfile::built_in_agent_profiles()
                            .unwrap_or_else(|_| {
                                let mut profiles = vec![CommandProfile::always_ask()];
                                if let Ok(read_only) = CommandProfile::read_only() {
                                    profiles.push(read_only);
                                }
                                profiles
                            });
                        ComboBox::from_id_salt("agent-chat-command-profile")
                            .selected_text(format!("Profile · {}", current_profile.name))
                            .show_ui(ui, |ui| {
                                for profile in &available_profiles {
                                    ui.selectable_value(
                                        &mut thread.profile_id,
                                        profile.id.clone(),
                                        &profile.name,
                                    )
                                    .on_hover_text(&profile.description);
                                }
                            })
                            .response
                            .on_hover_text(&current_profile.description);
                        show_active_permits(ui, thread);
                        can_send && (send || keyboard_send)
                    },
                )
                .inner
            });
        toolbar_rect = toolbar.response.rect;
        desired_card_height =
            attachments_height + desired_edit_height.ceil() + toolbar_rect.height().ceil();
        toolbar.inner
    };

    let frame_rect = prepared.frame.widget_rect(prepared.content_ui.min_rect());
    let input_area = Rect::from_min_max(
        frame_rect.min,
        Pos2::new(
            (frame_rect.max.x - scrollbar_strip).max(frame_rect.min.x),
            toolbar_rect.min.y,
        ),
    );
    if let Some(edit) = edit_response
        && !attachment_interacted
        && ui.rect_contains_pointer(input_area)
    {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
        let pointer_activates =
            ui.input(|input| input.pointer.primary_pressed() || input.pointer.primary_clicked());
        if !ui.memory(|memory| memory.has_focus(draft_id)) && pointer_activates {
            edit.request_focus();
            ui.ctx().request_repaint();
        }
    }

    let focused =
        ui.ctx().input(|input| input.focused) && ui.memory(|memory| memory.has_focus(draft_id));
    prepared.frame.stroke = if focused {
        Stroke::new(stroke_width, ui.visuals().selection.stroke.color)
    } else {
        Stroke::new(
            stroke_width,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        )
    };
    let _ = prepared.end(ui);

    (send, desired_card_height)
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
                        let scope_label = permit.scope.tier_label();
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
                            revoke = Some((permit.permit_id, false));
                        }
                        if ui.button("Revoke and cancel").clicked() {
                            revoke = Some((permit.permit_id, true));
                        }
                    });
                });
            }
        });
    })
    .response
    .on_hover_text("Inspect or revoke active permits covering this thread");
    if let Some((permit_id, cancel)) = revoke
        && let Err(error) = thread.decision_log.revoke_with_cancellation(
            permit_id,
            Timestamp::now(),
            Some("Revoked from Agent Chat composer".to_owned()),
            cancel,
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

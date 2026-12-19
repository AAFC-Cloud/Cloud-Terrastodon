use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_attachment::DecodedAttachment;
use super::durable_page::DurablePage;
use crate::background_load::launch;
use crate::background_load::load_with_activity;
use crate::capture_gui_failure::capture_gui_failure;
use crate::load_state::LoadState;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::agent_chat::ChatChange;
use cloud_terrastodon_shell::agent_chat::ChatSnapshot;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::CursorIcon;
use eframe::egui::Event;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Label;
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
use eyre::Result;
use jiff::Timestamp;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;
use std::time::Instant;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::escape_display;

/// A window-local editor. Only a successful append clears its input.
#[derive(Default)]
pub(super) struct AgentChatComposer {
    pub sending_blocked: bool,
    pub running: bool,
    pub blocked_enter: bool,
    pub(super) attaching: VecDeque<Receiver<Result<Vec<DecodedAttachment>>>>,
    pub(super) writing: bool,
    pub draft: String,
    pub draft_started_at: Option<Instant>,
    pub attachments: Vec<AgentChatAttachment>,
    pub vision: bool,
    pub steer: bool,
    pub save: bool,
    pub error: Option<DiagnosticReport>,
}
impl AgentChatComposer {
    fn record_error(&mut self, report: DiagnosticReport) {
        self.error = Some(report);
    }
}
const COMPOSER_PANEL_VERTICAL_MARGIN: f32 = 16.0;
const COMPOSER_STROKE_HEADROOM: f32 = 2.0;
const COMPOSER_TOOLBAR_RESERVED_HEIGHT: f32 = 40.0;

pub(super) fn show_composer_panel(
    ui: &mut Ui,
    thread: &mut AgentChatComposer,
    scrollbar_gutter: Margin,
) -> bool {
    let pane_height = ui.available_height();
    let panel_id = ui.make_persistent_id("agent-chat-composer");
    let max_panel_height = (pane_height * 0.50)
        .clamp(150.0, 420.0)
        .min((pane_height * 0.72).max(96.0));
    let min_panel_height = if thread.attachments.is_empty() {
        126.0_f32
    } else {
        220.0_f32
    }
    .min(max_panel_height);
    let measured_height_id = panel_id.with(("measured-card-height", ui.id()));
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
            show_composer_with_limit(ui, thread, max_composer_height)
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
pub(super) fn show_composer(ui: &mut Ui, thread: &mut AgentChatComposer) -> bool {
    let max_height = ui.available_height().max(120.0);
    show_composer_with_limit(ui, thread, max_height).0
}

fn show_composer_with_limit(
    ui: &mut Ui,
    thread: &mut AgentChatComposer,
    max_composer_height: f32,
) -> (bool, f32) {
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
                    ScrollArea::horizontal()
                        .id_salt("composer-attachments")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (index, attachment) in thread.attachments.iter().enumerate() {
                                    ui.push_id(index, |ui| {
                                        ui.vertical(|ui| {
                                            show_thumbnail(ui, index, &attachment.thumbnail);
                                            let button = ui.add_enabled(
                                                !thread.writing,
                                                Button::new("Remove").frame_when_inactive(false),
                                            );
                                            attachment_interacted |= button.hovered()
                                                || button.is_pointer_button_down_on()
                                                || button.clicked();
                                            if button.clicked() {
                                                remove = Some(index);
                                            }
                                        });
                                    });
                                }
                            })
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
                        .interactive(!thread.writing)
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
            thread.blocked_enter = false;
            if thread.draft.is_empty() && thread.attachments.is_empty() {
                thread.draft_started_at = None;
            } else {
                thread.draft_started_at.get_or_insert_with(Instant::now);
            }
        }
        edit_response = Some(edit);
        if AgentChatAttachment::take_paste_shortcut(ui, draft_id) {
            let vision = thread.vision;
            thread.attaching.push_back(launch(ui, move || {
                let images = AgentChatAttachment::from_clipboard()?;
                eyre::ensure!(
                    images.is_empty() || vision,
                    "this model does not advertise vision"
                );
                Ok(images)
            }));
        }
        let has_content = !thread.draft.trim().is_empty() || !thread.attachments.is_empty();
        let can_save = has_content && !thread.writing && thread.attaching.is_empty();
        let can_send = can_save && !thread.sending_blocked;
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
                        thread.steer = ui
                            .add_enabled(can_send && thread.running, Button::new("Steer"))
                            .on_disabled_hover_text("Steer requires an active run and a message.")
                            .clicked();
                        thread.save = ui
                            .add_enabled(can_save, Button::new("Save draft"))
                            .clicked();
                        if keyboard_send || can_send {
                            thread.blocked_enter = keyboard_send && !can_send;
                        }
                        if thread.writing {
                            ui.weak("Saving...");
                        } else if !thread.attaching.is_empty() {
                            ui.weak("Loading attachments...");
                        } else if thread.blocked_enter {
                            ui.weak(if !has_content {
                                "Enter a message first"
                            } else {
                                "Sending unavailable · check Mods or save a draft"
                            });
                        }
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

pub(super) fn show_permissions(
    ui: &mut Ui,
    app: &mut DurablePage<'_>,
    chat: &ChatSnapshot,
) -> Result<Option<ChatChange>> {
    let mut edit = None;
    let now = Timestamp::now();
    let mut profile = chat.profile.clone();
    let active = CommandProfile::resolve_built_in(&profile)?
        .ok_or_else(|| eyre::eyre!("Unknown profile"))?;
    let profiles = CommandProfile::built_in_agent_profiles()?;
    ui.strong("Command profile");
    ComboBox::from_id_salt("agent-chat-command-profile")
        .selected_text(&active.name)
        .show_ui(ui, |ui| {
            for p in profiles {
                if ui
                    .selectable_value(&mut profile, p.id, &p.name)
                    .on_hover_text(p.description)
                    .changed()
                {
                    edit = Some(ChatChange::Permissions {
                        profile: profile.clone(),
                        reads_until: None,
                    });
                }
            }
        });
    ui.weak(&active.description);
    if profile == CommandProfileId::manual() {
        ui.weak("Only action trees containing exclusively read effects qualify. Explicit prompts, denials and output sharing rules still apply.");
        if let Some(end) = chat.reads_until.filter(|end| *end > now) {
            ui.label(format!(
                "Reads permitted until {}",
                end.strftime("%Y-%m-%d %H:%M UTC")
            ));
            if ui.button("Revoke read access").clicked() {
                edit = Some(ChatChange::Permissions {
                    profile,
                    reads_until: None,
                });
            }
        } else if ui.button("Permit reads for 15 minutes").clicked() {
            edit = Some(ChatChange::Permissions {
                profile,
                reads_until: Some(now + std::time::Duration::from_secs(900)),
            });
        }
    }
    if ui.button("All rules and profiles").clicked() {
        app.navigation = Some(PortalTabOpen::Current(
            crate::portal_tab_target::PortalTabTarget::Page(
                crate::portal_page::PortalPage::AgentChatTools,
            ),
        ));
    }
    let path = app.rules.decision_log_path();
    let id = chat.status.chat_id;
    let key = Id::new(("chat-permits", id, &path));
    let mut scope_context = OperationAuthorizationScopeContext::default()
        .with_thread_id(chat.status.chat_id.to_string());
    if !chat.status.state.terminal()
        && let Some(call) = chat.calls.last()
    {
        scope_context = chat.review_scope(call.id);
    }
    // Even reading the decision log's revision takes a file lock.
    let (cached, current) = match load_with_activity(
        ui,
        key,
        chat.status.revision,
        Duration::from_secs(2),
        None,
        move |_| {
            let log = OperationAuthorizationDecisionLog::open_shared(path)?;
            let permits = log.active_permits_for_scope(&scope_context, now)?;
            Ok(Arc::new((log, permits)))
        },
    )? {
        LoadState::Loading => {
            ui.weak("Loading chat permissions...");
            return Ok(edit);
        }
        LoadState::Ready(cached) => (cached, true),
        LoadState::Refreshing(cached) => (cached, false),
    };
    let (log, permits) = cached.as_ref();
    if permits.is_empty() {
        ui.weak("No active permits for this chat.");
        return Ok(edit);
    }
    let mut revoke = None;
    ui.menu_button(format!("Active permits · {}", permits.len()), |ui| {
        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            for (index, (permit, uses)) in permits.iter().enumerate() {
                ui.push_id(index, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button("Actions", |ui| {
                            if ui.add_enabled(current, Button::new("Revoke")).clicked() {
                                revoke = Some((permit.permit_id, false));
                            }
                            if ui
                                .add_enabled(current, Button::new("Revoke and cancel"))
                                .clicked()
                            {
                                revoke = Some((permit.permit_id, true));
                            }
                        });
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
                        ui.add(Label::new(escape_display(&summary)).truncate())
                            .on_hover_text(escape_display(&permit.operation));
                    });
                });
            }
        });
    })
    .response
    .on_hover_text("Inspect or revoke active permits covering this thread");
    if let Some((permit_id, cancel)) = revoke {
        let log = log.clone();
        super::durable_chat::background(ui, id, move |ctx| {
            log.revoke_with_cancellation(
                permit_id,
                Timestamp::now(),
                Some("Revoked from Agent Chat".into()),
                cancel,
            )?;

            ctx.data_mut(|data| super::durable_chat::invalidate_chat(data, key));
            Ok(())
        });
    }
    Ok(edit)
}

pub(super) fn attach_dropped_images(ui: &Ui, thread: &mut AgentChatComposer, paths: Vec<PathBuf>) {
    // Queue new drops during a write, but only attach them to the next draft
    // once the current submit has completed.
    while !thread.writing
        && let Some(job) = thread.attaching.front()
    {
        let result = match job.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => Err(eyre::eyre!("Attachment worker stopped")),
        };
        thread.attaching.pop_front();
        match result {
            Ok(images) => thread.attachments.extend(
                images
                    .into_iter()
                    .map(|image| AgentChatAttachment::from_decoded(ui.ctx(), image)),
            ),
            Err(error) => thread.record_error(capture_gui_failure(
                error,
                "Could not attach Agent Chat image",
            )),
        }
    }
    if !paths.is_empty() {
        let vision = thread.vision;
        thread.attaching.push_back(launch(ui, move || {
            eyre::ensure!(vision, "this model does not advertise vision");
            paths
                .into_iter()
                .map(|path| AgentChatAttachment::from_file(&path))
                .collect()
        }));
    }
}

pub(super) fn show_thumbnail(ui: &mut Ui, index: usize, thumbnail: &TextureHandle) {
    ui.vertical(|ui| {
        ui.add(Image::new(thumbnail));
        ui.label(RichText::new(format!("Image {}", index + 1)).small());
    });
}

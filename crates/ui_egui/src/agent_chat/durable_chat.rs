use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_transcript::show_message;
use crate::app::MyApp;
use crate::chat_view::ChatView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_ollama_types::{OllamaMessage, OllamaMessageRole};
use cloud_terrastodon_shell::{AgentChatThreadId, agent_chat::*};
use eframe::egui::{self, ScrollArea, Ui};
use eyre::Result;
use std::time::Duration;

pub(super) fn inventory(app: &mut MyApp, ui: &mut Ui) -> Result<usize> {
    let store = app.agent_chat.approval_store().chats();
    ui.ctx().request_repaint_after(Duration::from_millis(500));
    let key = ui.make_persistent_id("durable-chat-inventory");
    let cached = ui.data(|d| d.get_temp::<(std::time::Instant, Vec<ChatStatus>)>(key));
    let rows = if let Some((at, rows)) = cached
        && at.elapsed() < Duration::from_millis(450)
    {
        rows
    } else {
        let rows = store.list()?;
        ui.data_mut(|d| d.insert_temp(key, (std::time::Instant::now(), rows.clone())));
        rows
    };
    if rows.is_empty() {
        return Ok(0);
    }
    use egui_extras::Column;
    let mut open = None;
    crate::inventory_table::show_inventory_table(ui, |table| {
        table
            .sense(egui::Sense::click())
            .column(Column::initial(290.).clip(true))
            .column(Column::initial(160.).clip(true))
            .column(Column::initial(70.))
            .column(Column::remainder())
            .header(28., |mut h| {
                for title in ["Title", "Model", "Queued", "State"] {
                    h.col(|ui| {
                        ui.strong(title);
                    });
                }
            })
            .body(|body| {
                body.rows(30., rows.len(), |mut row| {
                    let status = &rows[row.index()];
                    let target = PortalTabTarget::Chat {
                        id: status.chat_id,
                        view: ChatView::Conversation,
                    };
                    row.col(|ui| {
                        if ui.link(&status.title).clicked() {
                            open = Some(target.clone());
                        }
                    });
                    row.col(|ui| {
                        ui.label(status.model.as_str());
                    });
                    row.col(|ui| {
                        ui.label(status.pending.to_string());
                    });
                    row.col(|ui| {
                        ui.label(if status.paused {
                            "Paused".to_string()
                        } else {
                            status.state.label().to_string()
                        });
                    });
                    if row.response().clicked() {
                        open = Some(target);
                    }
                })
            });
    });
    if let Some(target) = open {
        app.navigate_current_tab(target)
    }
    Ok(rows.len())
}

fn pump(app: &MyApp, ui: &Ui, id: AgentChatThreadId, one: bool) -> Result<()> {
    let rules = app.agent_chat.approval_store();
    let store = rules.chats();
    let executor = app.executor.clone();
    let cache = app.work_cache.clone();
    let ctx = ui.ctx().clone();
    app.work_tracker.spawn_cancellable(
        app.executor.cancellation(),
        &tokio::runtime::Handle::current(),
        format!("Agent chat {id}"),
        async move |scope| {
            let executor = cache.job_executor(&executor.with_cancellation_scope(scope))?;
            let results = store.session(id)?;
            let result = store
                .drive(
                    id,
                    &rules,
                    &executor,
                    &results,
                    if one {
                        ChatDriveMode::Step
                    } else {
                        ChatDriveMode::Gui
                    },
                )
                .await;
            if let Err(e) = result {
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new(("chat-error", id)), format!("{e:#}"))
                });
            }
            ctx.request_repaint();
            Ok(())
        },
    )?;
    Ok(())
}

pub(super) fn show(
    app: &mut MyApp,
    ui: &mut Ui,
    id: AgentChatThreadId,
    view: ChatView,
) -> Result<()> {
    let store = app.agent_chat.approval_store().chats();
    ui.ctx().request_repaint_after(Duration::from_millis(350));
    let cache_key = egui::Id::new(("chat-projection", id));
    let cached =
        ui.data(|d| d.get_temp::<(std::time::Instant, std::sync::Arc<ChatSnapshot>)>(cache_key));
    let chat = if let Some((at, chat)) = cached
        && at.elapsed() < Duration::from_millis(300)
    {
        chat
    } else {
        let chat = std::sync::Arc::new(store.snapshot(id)?);
        ui.data_mut(|d| d.insert_temp(cache_key, (std::time::Instant::now(), chat.clone())));
        chat
    };
    let status = &chat.status;
    let error_key = egui::Id::new(("chat-error", id));
    if let Some(e) = ui.data(|d| d.get_temp::<String>(error_key)) {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().error_fg_color, e);
            if ui.button("Dismiss").clicked() {
                ui.data_mut(|d| d.remove::<String>(error_key));
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.strong(&status.title);
        ui.weak(format!(
            "{} · revision {} · {} queued",
            status.model, status.revision, status.pending
        ));
        if status.paused {
            ui.strong("Paused");
        } else {
            ui.label(status.state.label());
            if let ChatState::Failed(reason) = &status.state {
                ui.colored_label(ui.visuals().error_fg_color, reason);
            }
        }
    });
    let mut edit = None;
    let mut run = None;
    if let Some(driver) = chat.driver {
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("Managed by notebook {driver}"));
            if ui.button("Release notebook driver").clicked() {
                edit = Some(ChatChange::Driver(None));
            }
        });
    }
    let attempt = egui::Id::new(("chat-auto-run", id));
    if chat.driver.is_none()
        && !status.paused
        && matches!(status.state, ChatState::Idle)
        && status.pending > 0
        && ui.data(|d| d.get_temp::<u64>(attempt)) != Some(status.revision)
    {
        ui.data_mut(|d| d.insert_temp(attempt, status.revision));
        run = Some(false);
    }
    match view {
        ChatView::Conversation | ChatView::Permissions => {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(chat.driver.is_none(), egui::Button::new("Step"))
                    .clicked()
                {
                    run = Some(true)
                }
                if ui
                    .add_enabled(chat.driver.is_none(), egui::Button::new("Run"))
                    .clicked()
                {
                    run = Some(false)
                }
                if ui
                    .button(if status.paused { "Resume" } else { "Pause" })
                    .clicked()
                {
                    edit = Some(if status.paused {
                        ChatChange::Resumed
                    } else {
                        ChatChange::Paused
                    })
                }
                if ui
                    .add_enabled(!status.state.terminal(), egui::Button::new("Cancel"))
                    .clicked()
                {
                    edit = Some(ChatChange::Progress(ChatProgress::Cancelled))
                }
            });
            if let ChatState::AwaitingApproval { call, revision }
            | ChatState::AwaitingDisclosure { call, revision } = status.state
            {
                let record = chat.call(call)?;
                let share = matches!(status.state, ChatState::AwaitingDisclosure { .. });
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.strong(if share {
                        "Share output with the model?"
                    } else {
                        "Run this command?"
                    });
                    ui.monospace(record.expression().unwrap_or_default());
                    ScrollArea::vertical()
                        .max_height(160.)
                        .id_salt("review")
                        .show(ui, |ui| {
                            if share {
                                ui.monospace(format!("{:?}", record.outcome));
                            } else {
                                for stage in &record.stages {
                                    ui.label(format!(
                                        "{} · {:?}",
                                        stage.review.stage.invocation, stage.effects.direct_effects
                                    ));
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        for (allow, label) in [(true, "Approve once"), (false, "Deny")] {
                            if ui.button(label).clicked() {
                                edit = Some(ChatChange::Progress(ChatProgress::Decision {
                                    call,
                                    revision,
                                    allow,
                                }));
                                run = Some(false);
                            }
                        }
                    });
                });
            }
            if view == ChatView::Permissions {
                ScrollArea::vertical().show(ui, |ui| {
                    for c in &chat.calls {
                        ui.collapsing(
                            format!("{} · {:?} · output {:?}", c.id, c.execution, c.disclosure),
                            |ui| {
                                ui.monospace(format!("{:#?}", c.stages));
                            },
                        );
                    }
                });
            } else {
                let palette = AgentChatBubblePalette::for_visuals(ui.visuals());
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .max_height((ui.available_height() - 102.).max(80.))
                    .auto_shrink([false, false])
                    .id_salt(("transcript", id))
                    .show(ui, |ui| {
                        for m in chat.messages.iter().chain(chat.batch.iter()) {
                            let label = match m.message.role {
                                OllamaMessageRole::User => "You",
                                OllamaMessageRole::Assistant => "Assistant",
                                OllamaMessageRole::Tool => "Tool",
                                _ => "System",
                            };
                            ui.push_id(m.id, |ui| {
                                let pair = chat
                                    .calls
                                    .iter()
                                    .find(|c| c.model_reply.as_ref().is_some_and(|r| r.id == m.id));
                                if let Some(call) = pair {
                                    let local = match &call.outcome {
                                        ChatOutcome::Succeeded(s)
                                        | ChatOutcome::Rejected(s)
                                        | ChatOutcome::Failed(s) => s.as_str(),
                                        _ => m.message.content.as_str(),
                                    };
                                    super::agent_chat_transcript::show_message_with_pairing(
                                        ui,
                                        label,
                                        local,
                                        Some(&m.message.content),
                                        None,
                                        None,
                                        &[],
                                        None,
                                        None,
                                        call.expression().ok().as_deref(),
                                        None,
                                        &palette,
                                        false,
                                    );
                                } else if !m.message.content.is_empty() {
                                    show_message(
                                        ui,
                                        label,
                                        &m.message.content,
                                        &[],
                                        None,
                                        None,
                                        &palette,
                                        false,
                                    );
                                }
                                for (index, c) in m.message.tool_calls.iter().enumerate() {
                                    let text = c
                                        .function
                                        .arguments
                                        .get("command")
                                        .and_then(|raw| {
                                            facet_json::from_str::<String>(raw.as_ref()).ok()
                                        })
                                        .unwrap_or_else(|| {
                                            facet_json::to_string(c).unwrap_or_default()
                                        });
                                    ui.push_id(index, |ui| {
                                        show_message(
                                            ui,
                                            "Tool command",
                                            &text,
                                            &[],
                                            None,
                                            None,
                                            &palette,
                                            false,
                                        )
                                    });
                                }
                            });
                        }
                        for pending in &chat.queue {
                            ui.weak(format!("Queued · {}", pending.message.message.content));
                        }
                    });
                let key = egui::Id::new(("compose", id));
                let mut text = ui
                    .data_mut(|d| d.remove_temp::<String>(key))
                    .unwrap_or_default();
                let mut send = None;
                ui.horizontal(|ui| {
                    let input = ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .desired_width((ui.available_width() - 110.).max(70.))
                            .desired_rows(3)
                            .hint_text("Message"),
                    );
                    ui.vertical(|ui| {
                        if ui.button("Send").clicked()
                            || (input.has_focus()
                                && ui.input(|i| {
                                    i.modifiers.command && i.key_pressed(egui::Key::Enter)
                                }))
                        {
                            send = Some(ChatDelivery::Queue);
                        }
                        if ui.button("Steer").clicked() {
                            send = Some(ChatDelivery::Steer);
                        }
                        if ui.button("Save draft").clicked() && !text.trim().is_empty() {
                            edit = Some(ChatChange::Edit(ChatEdit::DraftCreated(ChatDraft::new(
                                User,
                                OllamaMessage::new(
                                    OllamaMessageRole::User,
                                    std::mem::take(&mut text),
                                ),
                            ))));
                        }
                    });
                });
                let images = AgentChatAttachment::take_dropped_images(ui.ctx(), ui.max_rect());
                let mut msg = OllamaMessage::new(OllamaMessageRole::User, text.clone());
                for path in images {
                    msg.images
                        .push(AgentChatAttachment::from_file(ui.ctx(), &path)?.image);
                }
                if !msg.images.is_empty() {
                    edit = Some(ChatChange::Edit(ChatEdit::DraftCreated(ChatDraft::new(
                        User, msg,
                    ))));
                    text.clear();
                } else if let Some(delivery) = send
                    && !text.trim().is_empty()
                {
                    edit = Some(ChatChange::Enqueued(QueuedMessage {
                        delivery,
                        message: ChatMessage::new(User, msg),
                    }));
                    text.clear();
                    run = Some(false);
                }
                ui.data_mut(|d| d.insert_temp(key, text));
            }
        }
        ChatView::History => {
            let key = egui::Id::new(("revision", id));
            let mut rev = ui
                .data(|d| d.get_temp::<u64>(key))
                .unwrap_or(status.revision);
            if ui
                .add(egui::Slider::new(&mut rev, 1..=status.revision).text("Revision"))
                .changed()
            {
                ui.data_mut(|d| d.insert_temp(key, rev));
            }
            if ui.button("Follow latest").clicked() {
                ui.data_mut(|d| d.remove::<u64>(key));
            }
            let history = store.history(id)?;
            let prefix = &history[..rev as usize];
            let snapshot = ChatSnapshot::replay(prefix)?;
            let text = facet_json::to_string_pretty(&snapshot)?;
            if ui.button("Copy history through this revision").clicked() {
                ui.ctx()
                    .copy_text(facet_json::to_string_pretty(&prefix.to_vec())?);
            }
            ScrollArea::both().show(ui, |ui| {
                ui.monospace(text);
            });
        }
        ChatView::Drafts => {
            ScrollArea::vertical().show(ui, |ui| {
                for draft in &chat.edits.drafts {
                    let key=ui.make_persistent_id(("draft-editor",id,draft.id()));
                    type Editor=(std::sync::Arc<ChatDraftLock>,ChatDraft);
                    ui.group(|ui| {
                        ui.weak(format!("{} · revision {}", draft.id(), draft.revision));
                        if let Some((lock,mut current))=ui.data_mut(|d|{let editor=d.get_temp::<Editor>(key);d.remove::<Editor>(key);editor}){
                            ui.add(egui::TextEdit::multiline(&mut current.message.message.content).desired_width(f32::INFINITY));
                            if ui.button("Save and release").clicked(){
                                let revised=current.revised(current.message.message.clone());
                                match lock.save(User,current.revision,revised){
                                    Ok(_)=>{ui.data_mut(|d| d.remove::<(std::time::Instant,std::sync::Arc<ChatSnapshot>)>(cache_key));ui.ctx().request_repaint();return;}
                                    Err(e)=>{ui.colored_label(ui.visuals().error_fg_color,e.to_string());}
                                }
                            }
                            if !ui.button("Discard edits and release").clicked(){
                                ui.data_mut(|d|d.insert_temp(key,(lock,current)));
                            }
                            return;
                        }
                        ui.label(&draft.message.message.content);
                        if ui.button("Edit").clicked(){
                            match store.lock_draft(id,draft.id(),false) {
                                Ok(lock)=>ui.data_mut(|d|d.insert_temp(key,(std::sync::Arc::new(lock),draft.clone()))),
                                Err(e)=>ui.data_mut(|d|d.insert_temp(error_key,e.to_string())),
                            };
                        }
                        if ui.button("Queue").clicked() {
                            edit = Some(ChatChange::Edit(ChatEdit::QueueEnqueued {
                                message_id: draft.id(),
                                delivery: ChatDelivery::Queue,
                                position: None,
                            }));
                        }
                    });
                }
                for q in &chat.queue {
                    ui.horizontal(|ui| {
                        if ui.button("Return to drafts").clicked() {
                            edit = Some(ChatChange::Edit(ChatEdit::QueueDequeued {
                                message_id: q.message.id,
                            }));
                        }
                        ui.label(&q.message.message.content);
                    });
                }
            });
        }
        ChatView::Settings => {
            ui.label(format!("Chat ID   {id}"));
            ui.label(&chat.system_prompt);
        }
        ChatView::Limits => {
            let usage = chat.usage(None)?;
            ui.label(format!(
                "{} messages · approximately {} text tokens · {} images excluded",
                usage.message_count, usage.estimated_text_tokens, usage.image_count
            ));
            for draft in &chat.edits.context_drafts {
                let usage = chat.usage(Some(draft.id))?;
                ui.label(format!(
                    "{} · {} messages · approximately {} tokens",
                    draft.id, usage.message_count, usage.estimated_text_tokens
                ));
            }
            let mut limits = chat.limits.clone();
            let measured = &usage.last_inference;
            let display = |n: Option<u64>| n.map_or_else(|| "unknown".into(), |n| n.to_string());
            ui.label(format!(
                "Last inference · {} prompt tokens · {} generated · {} loaded · {} model maximum",
                display(measured.prompt_tokens),
                display(measured.generated_tokens),
                display(measured.loaded_context),
                display(measured.model_maximum)
            ));
            ui.label(format!(
                "Estimated remaining {} · effective sharing allowance {}",
                display(usage.estimated_remaining),
                usage.effective_share_tokens
            ));
            ui.horizontal(|ui| {
                if let Some(max) = measured.model_maximum
                    && ui.button("Use model maximum").clicked()
                {
                    limits.context_tokens = Some(max);
                    edit = Some(ChatChange::Limits(limits.clone()));
                }
                if ui.button("Restore defaults").clicked() {
                    edit = Some(ChatChange::Limits(ChatLimits::default()));
                }
            });
            ui.label("Context tokens (zero uses the model default)");
            let mut n = limits.context_tokens.unwrap_or_default();
            let changed = ui.add(egui::DragValue::new(&mut n)).changed();
            limits.context_tokens = (n != 0).then_some(n);
            ui.label("Output sharing tokens");
            if ui
                .add(egui::DragValue::new(&mut limits.share_tokens))
                .changed()
                || changed
            {
                edit = Some(ChatChange::Limits(limits));
            }
        }
    }
    if let Some(change) = edit {
        store.append(id, None, User, change)?;
        ui.data_mut(|d| d.remove::<(std::time::Instant, std::sync::Arc<ChatSnapshot>)>(cache_key));
        ui.ctx().request_repaint();
    }
    if let Some(one) = run
        && chat.driver.is_none()
    {
        pump(app, ui, id, one)?;
    }
    Ok(())
}

use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_transcript::show_message;
use super::durable_page::DurablePage;
use super::transcript_copy::TranscriptCopy;
use crate::app::MyApp;
use crate::chat_view::ChatView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_ollama_types::{OllamaMessage, OllamaMessageRole};
use cloud_terrastodon_shell::{AgentChatThreadId, agent_chat::*};
use eframe::egui::{self, ScrollArea, Ui};
use eyre::Result;
use std::time::Duration;

pub(super) fn create(
    rules: &cloud_terrastodon_shell::AgentApprovalStore,
    model: cloud_terrastodon_ollama_types::OllamaModelName,
    title: String,
    images: Vec<cloud_terrastodon_ollama_types::OllamaImage>,
) -> Result<PortalTabTarget> {
    let store = rules.chats();
    let status = store.create(model, title, rules.prompt_store().load()?, User)?;
    if !images.is_empty() {
        let mut message = OllamaMessage::new(OllamaMessageRole::User, "");
        message.images = images;
        store.append(
            status.chat_id,
            None,
            User,
            ChatChange::Edit(ChatEdit::DraftCreated(ChatDraft::new(User, message))),
        )?;
    }
    Ok(PortalTabTarget::Chat {
        id: status.chat_id,
        view: ChatView::Conversation,
    })
}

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
    let rules = app.agent_chat.approval_store();
    let mut page = DurablePage {
        agent_chat: &mut app.agent_chat,
        rules: &rules,
        scope: app.executor.cancellation(),
        navigation: None,
    };
    let run = render(&mut page, ui, id, view)?;
    if let Some(open) = page.navigation {
        open.apply(app);
    }
    if let Some(one) = run {
        pump(app, ui, id, one)?;
    }
    Ok(())
}

pub(super) fn render(
    app: &mut DurablePage<'_>,
    ui: &mut Ui,
    id: AgentChatThreadId,
    view: ChatView,
) -> Result<Option<bool>> {
    let store = app.rules.chats();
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
    if !status.state.blocked() {
        app.agent_chat.pending_reviews.remove(&id);
    }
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
    if view != ChatView::History
        && let Some(driver) = chat.driver
    {
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("Managed by notebook {driver}"));
            if ui.button("Release notebook driver").clicked() {
                edit = Some(ChatChange::Driver(None));
            }
        });
    }
    let attempt = egui::Id::new(("chat-auto-run", id));
    if view != ChatView::History
        && chat.driver.is_none()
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
            let submitted = if view == ChatView::Permissions {
                ScrollArea::vertical()
                    .show(ui, |ui| -> Result<bool> {
                        let mut submitted = false;
                        for c in &chat.calls {
                            if let Some(revision) = pending_revision(&chat, c) {
                                submitted = show_review(app, ui, &chat, c, revision)?;
                            } else {
                                ui.collapsing(
                                    format!(
                                        "{} · {:?} · output {:?}",
                                        c.id, c.execution, c.disclosure
                                    ),
                                    |ui| {
                                        ui.monospace(format!("{:#?}", c.stages));
                                    },
                                );
                            }
                        }
                        Ok(submitted)
                    })
                    .inner?
            } else {
                let mut copy = TranscriptCopy::toolbar(ui, app, &chat, false)?;
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .max_height((ui.available_height() - 102.).max(80.))
                    .auto_shrink([false, false])
                    .id_salt(("transcript", id))
                    .show(ui, |ui| show_transcript(ui, &chat, Some(app), &mut copy))
                    .inner?
            };
            if submitted {
                ui.data_mut(|d| {
                    d.remove::<(std::time::Instant, std::sync::Arc<ChatSnapshot>)>(cache_key)
                });
                ui.ctx().request_repaint();
                if !status.paused {
                    run = Some(false);
                }
            }
            if view == ChatView::Conversation {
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
            let tab = egui::Id::new(("context-json", id));
            let mut json = ui.data(|d| d.get_temp::<bool>(tab)).unwrap_or_default();
            let mut rev = ui
                .data(|d| d.get_temp::<u64>(key))
                .unwrap_or(status.revision);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut json, false, "Rich");
                ui.selectable_value(&mut json, true, "JSON");
                ui.data_mut(|d| d.insert_temp(tab, json));
                ui.separator();
                if ui
                    .add(egui::Slider::new(&mut rev, 1..=status.revision).text("Revision"))
                    .changed()
                {
                    ui.data_mut(|d| d.insert_temp(key, rev));
                }
                if ui.button("Follow latest").clicked() {
                    rev = status.revision;
                    ui.data_mut(|d| d.remove::<u64>(key));
                }
            });
            if ui.button("Copy history through this revision").clicked() {
                let history = store.history(id)?;
                ui.ctx().copy_text(facet_json::to_string_pretty(
                    &history[..rev as usize].to_vec(),
                )?);
            }
            let snapshot_key = key.with("snapshot");
            let snapshot = if rev == status.revision {
                chat.clone()
            } else if let Some(saved) =
                ui.data(|d| d.get_temp::<std::sync::Arc<ChatSnapshot>>(snapshot_key))
                && saved.status.revision == rev
            {
                saved
            } else {
                let saved = std::sync::Arc::new(store.at(id, Some(rev))?);
                ui.data_mut(|d| d.insert_temp(snapshot_key, saved.clone()));
                saved
            };
            let mut copy = TranscriptCopy::toolbar(ui, app, &snapshot, true)?;
            if json {
                ui.weak("Full local snapshot · includes private results and excluded calls");
                let text_key = key.with("json");
                let text = if let Some((v, text)) =
                    ui.data(|d| d.get_temp::<(u64, std::sync::Arc<String>)>(text_key))
                    && v == rev
                {
                    text
                } else {
                    let text =
                        std::sync::Arc::new(facet_json::to_string_pretty(snapshot.as_ref())?);
                    ui.data_mut(|d| d.insert_temp(text_key, (rev, text.clone())));
                    text
                };
                ScrollArea::both().id_salt(("json", id)).show(ui, |ui| {
                    ui.monospace(text.as_str());
                });
            } else {
                ScrollArea::vertical()
                    .id_salt(("rich", id))
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| show_transcript(ui, &snapshot, None, &mut copy))
                    .inner?;
            }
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
            let policy = app.rules.load()?;
            let usage = chat.usage_with_policy(None, &policy)?;
            ui.label(format!(
                "{} messages · approximately {} text tokens · {} images excluded",
                usage.message_count, usage.estimated_text_tokens, usage.image_count
            ));
            for draft in &chat.edits.context_drafts {
                let usage = chat.usage_with_policy(Some(draft.id), &policy)?;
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
                "Requested {} · remaining {} · reserved {} · shared this batch {} · available for next result {}",
                usage.resolved_limits.context_tokens.map_or("runner default".to_string(),|n|n.to_string()),
                display(usage.estimated_remaining),
                usage.response_reserve,
                usage.batch_reply_tokens,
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
            let mut inherit = limits.share_tokens.is_none();
            let mut tokens = usage.resolved_limits.share_tokens.unwrap_or_default();
            let toggled = ui
                .checkbox(&mut inherit, "Inherit output sharing limit")
                .changed();
            let edited = ui
                .add_enabled(
                    !inherit,
                    egui::DragValue::new(&mut tokens).suffix(" tokens"),
                )
                .changed();
            if toggled || edited || changed {
                limits.share_tokens = (!inherit).then_some(tokens);
                edit = Some(ChatChange::Limits(limits));
            }
        }
    }
    if let Some(change) = edit {
        store.append(id, None, User, change)?;
        ui.data_mut(|d| d.remove::<(std::time::Instant, std::sync::Arc<ChatSnapshot>)>(cache_key));
        ui.ctx().request_repaint();
    }
    Ok(run.filter(|_| chat.driver.is_none()))
}

fn pending_revision(chat: &ChatSnapshot, record: &ChatToolCall) -> Option<u64> {
    match chat.status.state {
        ChatState::AwaitingApproval { call, revision }
        | ChatState::AwaitingDisclosure { call, revision }
            if call == record.id =>
        {
            Some(revision)
        }
        _ => None,
    }
}

fn show_review(
    app: &mut DurablePage<'_>,
    ui: &mut Ui,
    chat: &ChatSnapshot,
    record: &ChatToolCall,
    revision: u64,
) -> Result<bool> {
    ui.push_id((record.id, revision), |ui| {
        if matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }) {
            let palette = AgentChatBubblePalette::for_visuals(ui.visuals());
            show_message(
                ui,
                "Tool command",
                &record.expression().unwrap_or_default(),
                &[],
                None,
                None,
                &palette,
                false,
            );
        }
        ui.group(|ui| super::durable_review::DurableReview::show(app, ui, chat, record, revision))
            .inner
    })
    .inner
}

/// A history projection has no editor and displays exactly the disclosed tool replies.
fn show_transcript(
    ui: &mut Ui,
    chat: &ChatSnapshot,
    mut app: Option<&mut DurablePage<'_>>,
    copy: &mut TranscriptCopy,
) -> Result<bool> {
    let palette = AgentChatBubblePalette::for_visuals(ui.visuals());
    let mut submitted = false;
    let live = app.is_some();
    let key = egui::Id::new(("transcript-index", chat.status.chat_id, live));
    let projection = if let Some((rev, index)) =
        ui.data(|d| d.get_temp::<(u64, std::sync::Arc<ChatTranscript>)>(key))
        && rev == chat.status.revision
    {
        index
    } else {
        let index = std::sync::Arc::new(ChatTranscript::new(chat));
        ui.data_mut(|d| d.insert_temp(key, (chat.status.revision, index.clone())));
        index
    };
    if !live {
        super::agent_chat_transcript::show_system_prompt_bubble(
            ui,
            &chat.model_system_prompt(),
            &palette,
        );
    }
    // A generated batch appends one record per proposal, in proposal order.
    // Historical commands may repeat the very same expression.
    let batch = chat.batch.iter().filter(|_| live).map(|m| {
        (
            m,
            &chat.calls[chat.calls.len() - m.message.tool_calls.len()..],
        )
    });
    for (m, records) in chat.messages.iter().map(|m| (m, &[][..])).chain(batch) {
        let label = match m.message.role {
            OllamaMessageRole::User => "You",
            OllamaMessageRole::Assistant => "Assistant",
            OllamaMessageRole::Tool => "Tool",
            _ => "System",
        };
        ui.push_id(m.id, |ui| -> Result<()> {
            if records.is_empty() {
                copy.select(ui, chat, m.id, !live);
            }
            let pair = projection.reply(m.id).map(|i| &chat.calls[i]);
            if m.message.role == OllamaMessageRole::Tool {
                let local = pair
                    .filter(|_| live)
                    .and_then(ChatToolCall::local_text)
                    .unwrap_or(&m.message.content);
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
                    pair.and_then(|c| c.expression().ok()).as_deref(),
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
                let text = ChatTranscript::expression(c);
                ui.push_id(index, |ui| -> Result<()> {
                    if let Some(app) = app.as_deref_mut()
                        && let Some(record) = records.get(index)
                        && let Some(revision) = pending_revision(chat, record)
                    {
                        submitted = show_review(app, ui, chat, record, revision)?;
                        return Ok(());
                    }
                    let error = projection
                        .command(m.id, index)
                        .map(|i| &chat.calls[i])
                        .filter(|c| {
                            matches!(c.outcome, ChatOutcome::Failed(_) | ChatOutcome::Rejected(_))
                        })
                        .and_then(|c| {
                            if live {
                                c.local_text()
                            } else {
                                c.model_reply.as_ref().map(|r| r.message.content.as_str())
                            }
                        });
                    super::agent_chat_transcript::show_message_with_pairing(
                        ui,
                        "Tool command",
                        &text,
                        None,
                        None,
                        None,
                        &[],
                        None,
                        None,
                        None,
                        error,
                        &palette,
                        false,
                    );
                    Ok(())
                })
                .inner?;
            }
            Ok(())
        })
        .inner?;
    }
    if live {
        for pending in &chat.queue {
            ui.weak(format!("Queued · {}", pending.message.message.content));
        }
    }
    Ok(submitted)
}

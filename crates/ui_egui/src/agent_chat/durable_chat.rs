use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use super::agent_chat_transcript::show_message;
use super::durable_page::DurablePage;
use super::estimate_text_tokens::estimate_text_tokens;
use super::transcript_copy::TranscriptCopy;
use crate::app::MyApp;
use crate::chat_view::ChatView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::agent_chat::*;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::{self};
use eyre::Result;
use std::sync::Arc;
use std::sync::Weak;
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
            ChatChange::Edit(ChatEdit::DraftCreated(ChatDraft::new(
                CallerPrincipal::Human,
                message,
            ))),
        )?;
    }
    Ok(PortalTabTarget::Chat {
        id: status.chat_id,
        view: ChatView::Conversation,
    })
}

use crate::background_load::load;
use crate::background_load::load_with_activity;

pub(super) fn invalidate_chat(data: &mut egui::util::IdTypeMap, key: egui::Id) {
    // Keep displaying the last projection. Revoke any pre-write reader's right to publish.
    data.insert_temp(key.with("stale"), true);
    data.remove::<Weak<()>>(key.with("loading"));
}

pub(crate) fn load_inventory(
    ui: &mut Ui,
    app: &MyApp,
    store: ChatStore,
) -> Result<Option<Arc<ChatInventory>>> {
    ui.ctx().request_repaint_after(Duration::from_millis(500));
    let key = ui.make_persistent_id("durable-chat-inventory");
    load_with_activity(
        ui,
        key,
        0,
        Duration::from_millis(450),
        Some((
            &app.work_tracker,
            app.executor.cancellation(),
            "Loading chats",
        )),
        move |previous| store.inventory(previous.as_deref()).map(Arc::new),
    )
    .map(|state| state.visible())
}

pub(super) fn inventory(app: &mut MyApp, ui: &mut Ui) -> Result<Option<usize>> {
    let Some(inventory) = load_inventory(ui, app, app.agent_chat.approval_store().chats())? else {
        return Ok(None);
    };
    if inventory.rows.is_empty() {
        return Ok(Some(0));
    }
    let key = ui.make_persistent_id("chat-filters");
    let (mut search, mut sort, mut archived) = ui
        .data(|d| d.get_temp::<(String, u8, bool)>(key))
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut search).hint_text("Search chats"));
        for (i, label) in ["Updated", "Created", "Title"].iter().enumerate() {
            ui.selectable_value(&mut sort, i as u8, *label);
        }
        ui.checkbox(&mut archived, "Archived");
    });
    ui.data_mut(|d| d.insert_temp(key, (search.clone(), sort, archived)));
    let search = search.to_lowercase();
    let mut rows: Vec<_> = inventory
        .rows
        .iter()
        .filter(|s| {
            inventory.archived.contains(&s.chat_id) == archived
                && (s.title.to_lowercase().contains(&search)
                    || s.model.as_str().to_lowercase().contains(&search)
                    || s.chat_id.to_string().contains(&search))
        })
        .collect();
    match sort {
        0 => rows.sort_by_key(|s| std::cmp::Reverse(inventory.updated.get(&s.chat_id))),
        2 => rows.sort_by_cached_key(|s| s.title.to_lowercase()),
        _ => {}
    }
    let confirmation = key.with("confirm");
    let failure = key.with("error");
    if let Some(e) = ui.data_mut(|d| d.remove_temp::<String>(failure)) {
        ui.colored_label(ui.visuals().error_fg_color, &e);
        ui.data_mut(|d| d.insert_temp(failure, e.clone()));
    }
    if let Some((id, title, value)) =
        ui.data(|d| d.get_temp::<(AgentChatThreadId, String, bool)>(confirmation))
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} {title}?",
                if value { "Archive" } else { "Restore" }
            ));
            let confirm = ui.button("Confirm").clicked();
            if confirm || ui.button("Cancel").clicked() {
                ui.data_mut(|d| d.remove::<(AgentChatThreadId, String, bool)>(confirmation));
            }
            if confirm {
                let store = app.agent_chat.approval_store().chats();
                let ctx = ui.ctx().clone();
                tokio::task::spawn_blocking(move || {
                    let result = store.set_archived(id, value);
                    ctx.data_mut(|d| {
                        d.remove::<String>(failure);
                        if let Err(e) = result {
                            d.insert_temp(failure, format!("{e:#}"));
                        }
                    });
                    ctx.request_repaint();
                });
            }
        });
    }
    use egui_extras::Column;
    let mut open = None;
    crate::inventory_table::show_inventory_table(ui, |table| {
        table
            .sense(egui::Sense::click())
            .column(Column::initial(290.).clip(true))
            .column(Column::initial(164.).clip(true))
            .column(Column::initial(160.).clip(true))
            .column(Column::initial(70.))
            .column(Column::initial(130.))
            .column(Column::remainder())
            .header(28., |mut h| {
                for title in ["Title", "Created", "Model", "Queued", "State", "Actions"] {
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
                        ui.label(
                            status
                                .created_at
                                .to_zoned_datetime(jiff::tz::TimeZone::system())
                                .strftime("%Y-%m-%d %H:%M:%S")
                                .to_string(),
                        );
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
                    let mut clicked = false;
                    row.col(|ui| {
                        clicked = ui
                            .button(if archived { "Restore" } else { "Archive" })
                            .clicked();
                        if clicked {
                            ui.data_mut(|d| {
                                d.insert_temp(
                                    confirmation,
                                    (status.chat_id, status.title.clone(), !archived),
                                )
                            });
                        }
                    });
                    if !clicked && row.response().clicked() {
                        open = Some(target);
                    }
                })
            });
    });
    if let Some(target) = open {
        if let PortalTabTarget::Chat { id, .. } = &target
            && let Some(row) = rows.iter().find(|r| r.chat_id == *id)
        {
            app.agent_chat.titles.insert(*id, row.title.clone());
        }
        app.navigate_current_tab(target)
    }
    Ok(Some(inventory.rows.len()))
}

fn pump(app: &MyApp, ui: &Ui, id: AgentChatThreadId, one: bool) -> Result<()> {
    let rules = app.agent_chat.approval_store();
    let store = rules.chats();
    let executor = app.executor.clone();
    let cache = app.work_cache.clone();
    let ctx = ui.ctx().clone();
    let host = super::window_chat_host::WindowChatHost {
        id,
        ctx: ctx.clone(),
        authentication: app.account_authentication_updates.subscribe(),
        updates: app.agent_chat.live.sender.clone(),
    };
    app.work_tracker.spawn_cancellable(
        app.executor.cancellation(),
        &tokio::runtime::Handle::current(),
        format!("Agent chat {id}"),
        async move |scope| {
            let executor = cache.job_executor(&executor.with_cancellation_scope(scope))?;
            let results = store.session(id)?;
            let result = store
                .drive_with_host(
                    id,
                    &rules,
                    &executor,
                    &results,
                    if one {
                        ChatDriveMode::Step
                    } else {
                        ChatDriveMode::Gui
                    },
                    Some(&host),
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
    let store = rules.chats();
    ui.ctx().request_repaint_after(Duration::from_millis(350));
    let key = egui::Id::new(("chat-projection", id));
    let Some(chat) = load_with_activity(
        ui,
        key,
        0,
        Duration::from_millis(300),
        Some((
            &app.work_tracker,
            app.executor.cancellation(),
            "Loading conversation",
        )),
        move |_| store.shared_snapshot(id),
    )?
    .visible() else {
        return Ok(());
    };
    let mut page = DurablePage {
        tab: app.tabs.active_id(),
        mods: Some(&mut app.mods),
        agent_chat: &mut app.agent_chat,
        rules: &rules,
        scope: app.executor.cancellation(),
        navigation: None,
    };
    let run = render(&mut page, ui, chat.clone(), view)?;
    let retitle = egui::Id::new(("retitle", id));
    if ui
        .data_mut(|d| d.remove_temp::<bool>(retitle))
        .unwrap_or(false)
    {
        let executor = app.executor.clone();
        let ctx = ui.ctx().clone();
        let store = rules.chats();
        let snapshot = chat;
        let rules = rules.clone();
        app.work_tracker.spawn_cancellable(
            app.executor.cancellation(),
            &tokio::runtime::Handle::current(),
            "Generate chat title".to_owned(),
            async move |scope| {
                if let Err(e) = store
                    .generate_title(&snapshot, &rules, &executor.with_cancellation_scope(scope))
                    .await
                {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new(("chat-error", id)), format!("{e:#}"))
                    });
                }
                ctx.request_repaint();
                Ok(())
            },
        )?;
    }
    if let Some(open) = page.navigation {
        open.apply(app);
    }
    if let Some(one) = run {
        pump(app, ui, id, one)?;
    }
    Ok(())
}

pub(super) fn background(
    ui: &Ui,
    id: AgentChatThreadId,
    work: impl FnOnce(&egui::Context) -> Result<()> + Send + 'static,
) {
    let ctx = ui.ctx().clone();
    let writing = egui::Id::new(("chat-projection", id)).with("writing");
    ctx.data_mut(|d| *d.get_temp_mut_or_default::<u32>(writing) += 1);
    tokio::task::spawn_blocking(move || {
        let result = work(&ctx);
        ctx.data_mut(|d| {
            let count = d.get_temp_mut_or_default::<u32>(writing);
            *count = count.saturating_sub(1);
            if *count == 0 {
                d.remove::<u32>(writing);
            }
            if let Err(error) = result {
                d.insert_temp(egui::Id::new(("chat-error", id)), format!("{error:#}"));
            }
            invalidate_chat(d, egui::Id::new(("chat-projection", id)));
        });
        ctx.request_repaint();
    });
}

pub(super) fn render(
    app: &mut DurablePage<'_>,
    ui: &mut Ui,
    chat: Arc<ChatSnapshot>,
    view: ChatView,
) -> Result<Option<bool>> {
    let id = chat.status.chat_id;
    let store = app.rules.chats();
    let cache_key = egui::Id::new(("chat-projection", id));
    let status = &chat.status;
    if ui
        .data_mut(|d| d.remove_temp::<bool>(cache_key.with("clear")))
        .is_some()
    {
        app.agent_chat.composers.remove(&id);
    }
    if ui
        .data(|d| d.get_temp::<u32>(cache_key.with("writing")))
        .is_some()
    {
        ui.disable();
    }
    app.agent_chat.titles.insert(id, status.title.clone());
    if !status.state.blocked() {
        app.agent_chat.pending_reviews.remove(&(app.tab, id));
    }
    let refined = egui::Id::new(("refined", id));
    if let Some(thread) = ui.data_mut(|d| {
        let value = d.get_temp::<AgentChatThreadId>(refined);
        d.remove::<AgentChatThreadId>(refined);
        value
    }) {
        app.navigation = Some(crate::portal_tab_open::PortalTabOpen::Current(
            PortalTabTarget::Chat {
                id: thread,
                view: ChatView::Conversation,
            },
        ));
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
    let key = ui.make_persistent_id(("revision", id));
    if view == ChatView::Conversation && app.agent_chat.follow_latest.remove(&app.tab) == Some(id) {
        ui.data_mut(|d| {
            d.remove::<u64>(key);
            d.remove::<bool>(key.with("json-tab"));
        });
    }
    app.agent_chat.editors.retain(|(tab, thread, draft), _| {
        *tab != app.tab
            || (view == ChatView::Drafts
                && *thread == id
                && chat.edits.drafts.iter().any(|d| d.id() == *draft))
    });
    let mut rev = status.revision;
    let mut json = false;
    let mut view = view;
    if matches!(view, ChatView::Conversation | ChatView::History) {
        let tab = if view == ChatView::History {
            egui::Id::new(("context-json", id))
        } else {
            key.with("json-tab")
        };
        json = ui.data(|d| d.get_temp::<bool>(tab)).unwrap_or_default();
        rev = ui.data(|d| d.get_temp::<u64>(key)).unwrap_or(rev).min(rev);
        let history_store = store.clone();
        let through = status.revision;
        // A live conversation already has a revision range. Replay rich
        // history only once the user scrubs away from the tip or opens History.
        let steps = if !json && (view == ChatView::History || rev != through) {
            load_with_activity(
                ui,
                key.with("rich-steps"),
                through,
                Duration::MAX,
                None,
                move |_| history_store.rich_revisions(id, through).map(Arc::new),
            )?
            .visible()
        } else {
            None
        };
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut json, false, "Rich");
            ui.selectable_value(&mut json, true, "JSON");
            if !json && let Some(steps) = steps.as_ref().filter(|s| !s.is_empty()) {
                let mut index = steps.partition_point(|&n| n < rev).min(steps.len() - 1);
                if ui
                    .add(
                        egui::Slider::new(&mut index, 0..=steps.len() - 1)
                            .show_value(false)
                            .text("Revision"),
                    )
                    .changed()
                {
                    rev = steps[index];
                }
                ui.label(rev.to_string());
            } else {
                ui.add(egui::Slider::new(&mut rev, 1..=status.revision).text("Revision"));
            }
            if rev != status.revision || view == ChatView::History || json {
                ui.strong(if rev != status.revision {
                    "Archive · read only"
                } else {
                    "Read only"
                });
                if ui.button("Follow latest").clicked() {
                    rev = status.revision;
                    json = false;
                    if view == ChatView::History {
                        app.navigation = Some(crate::portal_tab_open::PortalTabOpen::Current(
                            PortalTabTarget::Chat {
                                id,
                                view: ChatView::Conversation,
                            },
                        ));
                    }
                }
            } else {
                ui.weak("Live");
            }
        });
        ui.data_mut(|d| {
            if rev == status.revision {
                d.remove::<u64>(key)
            } else {
                d.insert_temp(key, rev);
            }
            d.insert_temp(tab, json);
        });
        if rev != status.revision || json {
            view = ChatView::History;
        }
    }
    if view != ChatView::History {
        show_status(ui, &chat, false);
    }
    let mut ready = true;
    if view != ChatView::History
        && let Some(mods) = app.mods.as_deref_mut()
    {
        let (available, open) = mods.chat_ready(ui);
        ready = available;
        if open {
            app.navigation = Some(crate::portal_tab_open::PortalTabOpen::Current(
                PortalTabTarget::Page(crate::portal_page::PortalPage::Mods),
            ));
        }
    }
    let mut edit = None;
    let mut run = ui.data_mut(|d| d.remove_temp::<bool>(cache_key.with("resume")));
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
        && ready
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
                let reason = if status.paused {
                    "Chat paused. Resume to continue."
                } else if chat.driver.is_some() {
                    "Managed by a notebook"
                } else {
                    "Waiting for tools to become available"
                };
                for (label, one) in [("Step", true), ("Run", false)] {
                    if ui
                        .add_enabled(
                            ready && chat.driver.is_none() && !status.paused,
                            egui::Button::new(label),
                        )
                        .on_disabled_hover_text(reason)
                        .clicked()
                    {
                        run = Some(one);
                    }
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
                        if let Some(change) =
                            super::agent_chat_composer::show_permissions(ui, app, &chat)?
                        {
                            edit = Some(change);
                        }
                        ui.separator();
                        ui.strong("Tool decisions");
                        let mut submitted = false;
                        for c in &chat.calls {
                            if let Some(revision) = pending_revision(&chat, c) {
                                submitted = show_review(app, ui, &chat, c, revision)?;
                            } else {
                                ui.collapsing(
                                    format!(
                                        "{} · execution {} · output {}",
                                        c.id,
                                        gate(&c.execution),
                                        gate(&c.disclosure)
                                    ),
                                    |ui| {
                                        for stage in &c.stages {
                                            ui.monospace(&stage.review.stage.invocation);
                                            ui.weak(&stage.review.stage.operation_name);
                                        }
                                    },
                                );
                            }
                        }
                        Ok(submitted)
                    })
                    .inner?
            } else {
                use super::agent_chat_composer::attach_dropped_images;
                use super::agent_chat_composer::show_composer_panel;
                let vision = app
                    .agent_chat
                    .models
                    .models
                    .iter()
                    .find(|m| m.name == status.model)
                    .is_some_and(|m| {
                        m.capabilities.contains(
                            &cloud_terrastodon_ollama_types::OllamaModelCapability::Vision,
                        )
                    });
                let composer = app.agent_chat.composers.entry(id).or_default();
                composer.vision = vision;
                composer.running = !status.state.terminal() && !status.paused;
                composer.sending_blocked = !ready;
                let paths = AgentChatAttachment::take_dropped_images(ui.ctx(), ui.max_rect());
                attach_dropped_images(ui, composer, paths);
                if let Some(error) = &composer.error {
                    ui.colored_label(ui.visuals().error_fg_color, error.report.to_string());
                    if ui.button("Dismiss attachment error").clicked() {
                        composer.error = None;
                    }
                }
                if ui
                    .data(|d| d.get_temp::<bool>(cache_key.with("saved")))
                    .is_some()
                {
                    if composer.draft.is_empty() && composer.attachments.is_empty() {
                        ui.weak(format!(
                            "Draft saved · Drafts ({})",
                            chat.edits.drafts.len()
                        ));
                    } else {
                        ui.data_mut(|d| d.remove::<bool>(cache_key.with("saved")));
                    }
                }
                let send = show_composer_panel(ui, composer, egui::Margin::ZERO);
                if composer.save || (ready && (send || composer.steer)) {
                    let mut msg =
                        OllamaMessage::new(OllamaMessageRole::User, composer.draft.clone());
                    msg.images = composer
                        .attachments
                        .iter()
                        .map(|a| a.image.clone())
                        .collect();
                    let save = composer.save;
                    let change = if save {
                        ChatChange::Edit(ChatEdit::DraftCreated(ChatDraft::new(
                            CallerPrincipal::Human,
                            msg,
                        )))
                    } else {
                        ChatChange::Enqueued(QueuedMessage {
                            delivery: if composer.steer {
                                ChatDelivery::Steer
                            } else {
                                ChatDelivery::Queue
                            },
                            message: ChatMessage::new(User, msg),
                        })
                    };
                    edit = Some(change);

                    if !save && !status.paused {
                        run = Some(false);
                    }
                }
                let mut copy = TranscriptCopy::toolbar(ui, app, &chat, false)?;
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .id_salt(("transcript", id))
                    .show(ui, |ui| show_transcript(ui, &chat, Some(app), &mut copy))
                    .inner?
            };
            if submitted {
                // Only the successful background write may resume the driver.
                // A simultaneous manual Step or Run would race the journal.
                run = None;
                ui.ctx().request_repaint();
            }
        }
        ChatView::History => {
            if ui.button("Copy history through this revision").clicked() {
                let reader = store.clone();
                background(ui, id, move |ctx| {
                    let history = reader.history(id)?;
                    let end = (rev as usize).min(history.len());
                    ctx.copy_text(facet_json::to_string_pretty(&history[..end].to_vec())?);
                    Ok(())
                });
            }
            let snapshot_key = key.with("snapshot");
            let snapshot = if rev == status.revision {
                chat.clone()
            } else {
                let reader = store.clone();
                let Some(snapshot) = load(ui, snapshot_key, rev, Duration::MAX, move |_| {
                    reader.at(id, Some(rev)).map(Arc::new)
                })?
                else {
                    return Ok(None);
                };
                snapshot
            };
            show_status(ui, &snapshot, true);
            let mut copy = TranscriptCopy::toolbar(ui, app, &snapshot, true)?;
            if json {
                ui.weak("Full local snapshot · includes private results and excluded calls");
                let text_key = key.with("json");
                let Some(lines) = load(ui, text_key, rev, Duration::MAX, move |_| {
                    let text = facet_json::to_string_pretty(snapshot.as_ref())?;
                    Ok(Arc::new(
                        text.lines().map(str::to_owned).collect::<Vec<_>>(),
                    ))
                })?
                else {
                    return Ok(None);
                };
                ScrollArea::both().id_salt(("json", id)).show_rows(
                    ui,
                    ui.text_style_height(&egui::TextStyle::Monospace),
                    lines.len(),
                    |ui, range| {
                        for line in &lines[range] {
                            ui.add(
                                egui::Label::new(egui::RichText::new(line).monospace()).extend(),
                            );
                        }
                    },
                );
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
                    let key = (app.tab, id, draft.id());
                    ui.group(|ui| {
                        ui.weak(format!("{} · revision {}", draft.id(), draft.revision));
                        ui.push_id(draft.revision, |ui| {
                            for thumbnail in AgentChatAttachment::thumbnails(ui, &draft.message) {
                                ui.image(&thumbnail);
                            }
                        });
                        let editor = app
                            .agent_chat
                            .editors
                            .get(&key)
                            .and_then(|slot| slot.lock().ok()?.take());
                        if let Some((lock, mut current)) = editor {
                            ui.add(
                                egui::TextEdit::multiline(&mut current.message.message.content)
                                    .desired_width(f32::INFINITY),
                            );
                            if ui.button("Save and release").clicked() {
                                let revised = current.revised(
                                    CallerPrincipal::Human,
                                    current.message.message.clone(),
                                );
                                let slot = app.agent_chat.editors.entry(key).or_default();
                                let weak = Arc::downgrade(slot);
                                background(ui, id, move |_| {
                                    if let Err(error) = lock.save(User, current.revision, revised) {
                                        if let Some(slot) = weak.upgrade() {
                                            *slot.lock().map_err(|_| {
                                                eyre::eyre!("Draft editor unavailable")
                                            })? = Some((lock, current));
                                        }
                                        return Err(error);
                                    }
                                    Ok(())
                                });
                                return;
                            }
                            if ui.button("Discard edits and release").clicked() {
                                app.agent_chat.editors.remove(&key);
                            } else if let Ok(mut slot) =
                                app.agent_chat.editors.entry(key).or_default().lock()
                            {
                                *slot = Some((lock, current));
                            }
                            return;
                        }
                        ui.label(&draft.message.message.content);
                        if ui.button("Edit").clicked() {
                            let store = store.clone();
                            let draft = draft.clone();
                            let weak =
                                Arc::downgrade(app.agent_chat.editors.entry(key).or_default());
                            background(ui, id, move |_| {
                                let lock = store.lock_draft(id, draft.id(), false)?;
                                if let Some(slot) = weak.upgrade() {
                                    *slot
                                        .lock()
                                        .map_err(|_| eyre::eyre!("Draft editor unavailable"))? =
                                        Some((lock, draft));
                                }
                                Ok(())
                            });
                        }
                        if ui.button("Delete draft").clicked() {
                            edit = Some(ChatChange::Edit(ChatEdit::DraftRemoved(draft.id())));
                        }
                        if ui.add_enabled(ready, egui::Button::new("Queue")).clicked() {
                            edit = Some(ChatChange::Edit(ChatEdit::QueueEnqueued {
                                message_id: draft.id(),
                                delivery: ChatDelivery::Queue,
                                position: None,
                            }));
                        }
                    });
                }
                for (index, q) in chat.queue.iter().enumerate() {
                    ui.horizontal(|ui| {
                        for (label, next) in [
                            ("↑", index.checked_sub(1)),
                            ("↓", (index + 1 < chat.queue.len()).then_some(index + 1)),
                        ] {
                            if ui
                                .add_enabled(next.is_some(), egui::Button::new(label))
                                .clicked()
                                && let Some(next) = next
                            {
                                let mut order: Vec<_> =
                                    chat.queue.iter().map(|q| q.message.id).collect();
                                order.swap(index, next);
                                edit = Some(ChatChange::Edit(ChatEdit::QueueReordered { order }));
                            }
                        }
                        if ui.button("Cancel delivery").clicked() {
                            edit = Some(ChatChange::Edit(ChatEdit::QueueCancelled {
                                message_id: q.message.id,
                            }));
                        }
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
            let key = ui.make_persistent_id(("edit-title", id, &status.title));
            let mut title = ui
                .data(|d| d.get_temp::<String>(key))
                .unwrap_or_else(|| status.title.clone());
            ui.horizontal(|ui| {
                ui.label("Title");
                if ui.text_edit_singleline(&mut title).changed() {
                    ui.data_mut(|d| d.insert_temp(key, title.clone()));
                }
                if ui.button("Rename").clicked() {
                    match title.parse() {
                        Ok(name) => edit = Some(ChatChange::Renamed(name)),
                        Err(e) => {
                            ui.data_mut(|d| d.insert_temp(error_key, format!("{e}")));
                        }
                    }
                }
                if ui
                    .add_enabled(
                        status.state.terminal() && !chat.messages.is_empty(),
                        egui::Button::new("Recompute title"),
                    )
                    .clicked()
                {
                    ui.data_mut(|d| d.insert_temp(egui::Id::new(("retitle", id)), true));
                }
            });
            ui.add_enabled_ui(status.state.terminal(),|ui|{
                egui::ComboBox::from_id_salt(("chat-model",id)).selected_text(status.model.as_str()).show_ui(ui,|ui|{
                    for model in &app.agent_chat.models.models{
                        if model.remote_model.is_some()||model.remote_host.is_some() || (!model.capabilities.is_empty()&&!model.capabilities.contains(&cloud_terrastodon_ollama_types::OllamaModelCapability::Completion)){continue;}
                        if ui.selectable_label(status.model==model.name,model.name.as_str()).clicked(){
                            edit=Some(ChatChange::Model(model.name.clone()));
                        }
                    }
                });
            });
            ui.separator();
            ScrollArea::vertical().show(ui, |ui| ui.label(&chat.system_prompt));
        }
        ChatView::Limits => {
            let rules = app.rules.clone();
            let source = chat.clone();
            let usage_key =
                cache_key.with(("usage", rules.generation(), app.agent_chat.rules_generation));
            let Some(cached) = load(ui, usage_key, status.revision, Duration::MAX, move |_| {
                let policy = source.policy(&rules)?;
                let usage = source.usage_with_policy(None, &policy)?;
                let drafts = source
                    .edits
                    .context_drafts
                    .iter()
                    .map(|draft| source.usage_with_policy(Some(draft.id), &policy))
                    .collect::<Result<Vec<_>>>()?;
                Ok(Arc::new((usage, drafts)))
            })?
            else {
                return Ok(None);
            };
            let (usage, drafts) = cached.as_ref();
            ui.label(format!(
                "{} messages · approximately {} text tokens · {} images excluded",
                usage.message_count, usage.estimated_text_tokens, usage.image_count
            ));
            for (draft, usage) in chat.edits.context_drafts.iter().zip(drafts) {
                ui.label(format!(
                    "{} · {} messages · approximately {} tokens",
                    draft.id, usage.message_count, usage.estimated_text_tokens
                ));
            }
            let draft_key = ui.make_persistent_id((
                "limits",
                id,
                chat.limits.context_tokens,
                chat.limits.share_tokens,
            ));
            let mut limits = ui
                .data(|d| d.get_temp::<ChatLimits>(draft_key))
                .unwrap_or_else(|| chat.limits.clone());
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
            let context = ui.add(egui::DragValue::new(&mut n));
            #[cfg(test)]
            ui.data_mut(|d| d.insert_temp(cache_key.with("context-rect"), context.rect));
            limits.context_tokens = (n != 0).then_some(n);
            let mut inherit = limits.share_tokens.is_none();
            let mut tokens = limits
                .share_tokens
                .or(usage.resolved_limits.share_tokens)
                .unwrap_or_default();
            let toggled = ui
                .checkbox(&mut inherit, "Inherit output sharing limit")
                .changed();
            let edited = ui.add_enabled(
                !inherit,
                egui::DragValue::new(&mut tokens).suffix(" tokens"),
            );
            limits.share_tokens = (!inherit).then_some(tokens);
            let dirty = limits.context_tokens != chat.limits.context_tokens
                || limits.share_tokens != chat.limits.share_tokens;
            if dirty
                && (toggled
                    || context.drag_stopped()
                    || context.lost_focus()
                    || edited.drag_stopped()
                    || edited.lost_focus())
                && edit.is_none()
            {
                edit = Some(ChatChange::Limits(limits.clone()));
            }
            ui.data_mut(|d| {
                if dirty && edit.is_none() {
                    d.insert_temp(draft_key, limits);
                } else {
                    d.remove::<ChatLimits>(draft_key)
                }
            });
        }
    }
    if let Some(change) = edit {
        let saved = matches!(change, ChatChange::Edit(ChatEdit::DraftCreated(_)));
        let clear = matches!(
            change,
            ChatChange::Edit(ChatEdit::DraftCreated(_)) | ChatChange::Enqueued(_)
        );
        let resume = run.take().filter(|_| chat.driver.is_none());
        background(ui, id, move |ctx| {
            store.append(id, None, User, change)?;
            if saved {
                ctx.data_mut(|d| d.insert_temp(cache_key.with("saved"), true));
            }
            if clear {
                ctx.data_mut(|d| d.insert_temp(cache_key.with("clear"), true));
            }
            if let Some(one) = resume {
                ctx.data_mut(|d| d.insert_temp(cache_key.with("resume"), one));
            }
            Ok(())
        });
    }
    Ok(run.filter(|_| chat.driver.is_none()))
}

fn show_status(ui: &mut Ui, chat: &ChatSnapshot, read_only: bool) {
    let status = &chat.status;
    ui.horizontal_wrapped(|ui| {
        ui.weak(format!("{} · revision {}", status.model, status.revision));
        ui.strong(&chat.last_change);
        ui.separator();
        if status.paused {
            ui.strong("Paused");
        }
        ui.label(status.state.label());
        if status.pending > 0 {
            ui.weak(format!("· {} queued", status.pending));
        }
        if let ChatState::Failed(reason) = &status.state {
            ui.colored_label(ui.visuals().error_fg_color, reason);
        }
    });
    if read_only && let Some(batch) = &chat.batch {
        ui.horizontal(|ui| {
            ui.weak("Pending tool exchange");
            let commands = batch
                .message
                .tool_calls
                .iter()
                .map(ChatTranscript::expression)
                .collect::<Vec<_>>()
                .join("  ·  ");
            ui.add(egui::Label::new(egui::RichText::new(&commands).monospace()).truncate())
                .on_hover_text(commands);
        })
        .response
        .on_hover_text(
            "CT adds the assistant call and its tool replies to model context together \
             when all replies are ready.",
        );
    }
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

fn show_local_embed(
    ui: &mut Ui,
    index: usize,
    active: (AgentChatThreadId, u64, Option<ChatCallId>),
    cached: Option<(AgentChatThreadId, u64, ChatCallId, String)>,
) -> bool {
    let preview =
        cached.filter(|(chat, revision, call, _)| (*chat, *revision, Some(*call)) == active);
    ui.group(|ui| {
        if let Some((_, _, _, text)) = preview {
            ui.strong(format!("Local tool result #{index}"));
            ui.monospace(text.chars().take(2048).collect::<String>());
            true
        } else {
            ui.weak(format!("Tool result #{index} unavailable"));
            false
        }
    })
    .inner
}
#[test]
fn local_result_cards_leave_assistant_markers_inert() {
    let message = String::from("read [[tool-result:#2]] [[tool-result:#8]]");
    let mut rendered = vec![];
    let chat = AgentChatThreadId::new();
    let call = ChatCallId::default();
    let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
        rendered.clear();
        for index in cloud_terrastodon_shell::tool_result_embeds(&message) {
            let cached = (index == 2).then(|| (chat, 3, call, "local only".to_owned()));
            for key in [
                (chat, 3, Some(call)),
                (AgentChatThreadId::new(), 3, Some(call)),
                (chat, 2, Some(call)),
                (chat, 3, Some(ChatCallId::default())),
            ] {
                rendered.push(show_local_embed(ui, index, key, cached.clone()));
            }
        }
    });
    output.textures_delta.clear();
    assert_eq!(
        rendered,
        [true, false, false, false, false, false, false, false]
    );
    assert_eq!(message, "read [[tool-result:#2]] [[tool-result:#8]]");
}
pub(super) fn typed_result(
    app: &DurablePage<'_>,
    chat: &ChatSnapshot,
    call: &ChatToolCall,
) -> Result<Option<AgentChatToolResult>> {
    let Some((index, output)) = app
        .rules
        .chats()
        .session(chat.status.chat_id)?
        .for_call(call.id)?
    else {
        return Ok(None);
    };
    let model_text = call.model_reply.as_ref().map(|m| m.message.content.clone());
    let status = match model_text.as_deref() {
        None => AgentChatToolResultStatus::AwaitingApproval,
        Some(text) => {
            AgentChatToolResultStatus::disclosure(Some(call), text, Some(text) != call.local_text())
        }
    };
    Ok(Some(AgentChatToolResult {
        index,
        output,
        status,
        estimated_response_tokens: model_text.as_deref().map(estimate_text_tokens),
        model_text,
        execution_duration: Some(Duration::from_millis(call.execution_millis)),
    }))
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
                &display_command(record),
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
    super::agent_chat_transcript::show_system_prompt_bubble(
        ui,
        &chat.model_system_prompt(),
        &palette,
    );
    // A generated batch appends one record per proposal, in proposal order.
    // Historical commands may repeat the very same expression.
    let batch = chat.batch.iter().filter(|_| live).map(|m| {
        (
            m,
            &chat.calls[chat.calls.len().saturating_sub(m.message.tool_calls.len())..],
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
                if let Some(page) = app.as_deref_mut()
                    && let Some(call) = pair
                    && let Some(result) = typed_result(page, chat, call)?
                {
                    result.show(
                        ui,
                        Some(&display_command(call)),
                        page.scope,
                        &mut page.navigation,
                    );
                    return Ok(());
                }
                let local = pair
                    .filter(|_| live)
                    .and_then(ChatToolCall::local_text)
                    .unwrap_or(&m.message.content);
                super::agent_chat_transcript::show_message_with_pairing(
                    ui,
                    label,
                    local,
                    Some(&m.message.content),
                    pair,
                    app.as_deref()
                        .and_then(|p| pair.and_then(|c| p.agent_chat.live.errors.get(&c.id))),
                    None,
                    &[],
                    Some(estimate_text_tokens(local)),
                    pair.and_then(|c| {
                        AgentChatTokenRate::from_estimated(
                            estimate_text_tokens(local),
                            Duration::from_millis(c.execution_millis),
                        )
                    }),
                    pair.map(display_command).as_deref(),
                    None,
                    &palette,
                    false,
                );
            } else if !m.message.content.is_empty() || !m.message.images.is_empty() {
                let thumbnails = AgentChatAttachment::thumbnails(ui, m);
                let rate = chat.measurements.get(&m.id).and_then(|stats| {
                    AgentChatTokenRate::from_ollama_eval(
                        stats.generated_tokens?,
                        Duration::from_nanos(stats.eval_nanos?),
                    )
                });
                show_message(
                    ui,
                    label,
                    &m.message.content,
                    &thumbnails,
                    Some(estimate_text_tokens(&m.message.content)),
                    rate,
                    &palette,
                    false,
                );
                if label == "Assistant" {
                    for index in cloud_terrastodon_shell::tool_result_embeds(&m.message.content) {
                        let visible = chat.calls.get(index).and_then(|call| {
                            let reply = call.model_reply.as_ref()?;
                            chat.messages
                                .iter()
                                .take_while(|entry| entry.id != m.id)
                                .find(|entry| entry.id == reply.id)?;
                            Some(call)
                        });
                        let preview = if let (Some(page), Some(call)) = (app.as_deref(), visible) {
                            let session = page.rules.chats().session(chat.status.chat_id)?;
                            session.preview(call.id, index).map(|text| {
                                (chat.status.chat_id, chat.status.revision, call.id, text)
                            })
                        } else {
                            None
                        };
                        ui.push_id((chat.status.chat_id, chat.status.revision, index), |ui| {
                            show_local_embed(
                                ui,
                                index,
                                (
                                    chat.status.chat_id,
                                    chat.status.revision,
                                    chat.calls.get(index).map(|c| c.id),
                                ),
                                preview,
                            );
                        });
                    }
                }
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
                    let record = records
                        .get(index)
                        .or_else(|| projection.command(m.id, index).map(|i| &chat.calls[i]));
                    let error = record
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
                    if let Some(page) = app.as_deref_mut()
                        && let Some(call) = record
                        && !call.stages.is_empty()
                        && matches!(
                            call.outcome,
                            ChatOutcome::Succeeded(_)
                                | ChatOutcome::Failed(_)
                                | ChatOutcome::Rejected(_)
                        )
                    {
                        return super::durable_review::DurableReview::completed(
                            page, ui, chat, call, error,
                        );
                    }
                    super::agent_chat_transcript::show_message_with_pairing(
                        ui,
                        "Tool command",
                        &text,
                        None,
                        None,
                        None,
                        app.as_deref_mut().and_then(|p| {
                            record.and_then(|c| p.agent_chat.live.logs.get_mut(&c.id))
                        }),
                        &[],
                        Some(estimate_text_tokens(&text)),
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
    if let Some(page) = app
        && matches!(chat.status.state, ChatState::Inferring)
        && let Some((revision, text)) = page.agent_chat.live.previews.get(&chat.status.chat_id)
        && Some(*revision) == chat.request_revision
    {
        ui.push_id(("partial", revision), |ui| {
            show_message(
                ui,
                "Assistant",
                text,
                &[],
                Some(estimate_text_tokens(text)),
                None,
                &palette,
                true,
            )
        });
    }
    if live {
        for pending in &chat.queue {
            ui.weak(format!("Queued · {}", pending.message.message.content));
        }
    }
    Ok(submitted)
}

fn display_command(call: &ChatToolCall) -> String {
    match call.expression() {
        Ok(command) => command,
        Err(error) => format!("Invalid tool command ({error:#})"),
    }
}

pub(super) fn gate(value: &ChatGate) -> &'static str {
    match value {
        ChatGate::Unreviewed => "not reviewed",
        ChatGate::Pending { .. } => "pending",
        ChatGate::Allowed => "allowed",
        ChatGate::Approved => "approved",
        ChatGate::Denied => "denied",
    }
}

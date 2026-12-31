use crate::agent_chat::show_markdown;
use crate::app::MyApp;
use crate::background_load::load;
use crate::capture_gui_failure::capture_gui_failure;
use crate::diagnostic_page::show_diagnostic;
use crate::format_timestamp;
use crate::notebook_view::NotebookView;
use crate::portal_tab_open::PortalTabOpen;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookEvent;
use cloud_terrastodon_shell::NotebookEventKind;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookRevision;
use cloud_terrastodon_shell::NotebookSnapshot;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::Margin;
use eframe::egui::Panel;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Slider;
use eframe::egui::SliderClamping;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::sync::Arc;
use std::time::Duration;

/// Render the Sync.in / PiratePad-style History timeline scrubber blade for one Notebook.
pub(crate) fn show_notebook_history(app: &mut MyApp, ui: &mut Ui, notebook_id: NotebookId) {
    let store = app.notebooks.store().clone();
    if let Some(id) = app.notebooks.completed(ui) {
        if id != notebook_id {
            PortalTabOpen::Current(NotebookView::Editor.target(id)).apply(app);
            return;
        }
        if let Some(ws) = app.notebooks.open.get_mut(&id) {
            ws.history_selected_revision = None;
        }
    }
    let revision = app
        .notebooks
        .open
        .get(&notebook_id)
        .map_or(0, |ws| ws.revision.as_u64());
    let previews = app
        .notebooks
        .open
        .get(&notebook_id)
        .map(|ws| ws.history_previews())
        .unwrap_or_default();
    let version = Id::new((revision, previews.keys().next_back())).value();
    let key = ui.make_persistent_id(("events", store.notebook_path(notebook_id)));
    let events = match load(ui, key, version, Duration::MAX, move |_| {
        let mut events = store.load_events(notebook_id)?;
        for event in &mut events {
            if let NotebookEventKind::CellExecuted { summary, .. } = &mut event.kind {
                summary.preview = previews.get(&event.revision).cloned();
            }
        }
        Ok(Arc::new(events))
    }) {
        Ok(Some(events)) => events,
        Ok(None) => {
            ui.weak("Loading notebook history...");
            return;
        }
        Err(error) => {
            let report = capture_gui_failure(error, "Could not load notebook history");
            ui.label("Could not load this notebook's append-only revision log.");
            show_diagnostic(ui, &report);
            return;
        }
    };
    let latest_rev = events
        .last()
        .map(|event| event.revision)
        .unwrap_or(NotebookRevision::INITIAL);
    let current_selected = app
        .notebooks
        .open
        .get(&notebook_id)
        .and_then(|workspace| workspace.history_selected_revision)
        .unwrap_or(latest_rev)
        .min(latest_rev);

    let mut selected_raw = current_selected.as_u64();
    let latest_raw = latest_rev.as_u64();
    let mut restore_requested = false;
    let mut fork_requested = false;

    // Top scrubber toolbar
    Frame::NONE
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(6)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Timeline scrubber");
                if ui
                    .add_enabled(selected_raw > 0, Button::new("◀ Prev"))
                    .clicked()
                {
                    selected_raw = selected_raw.saturating_sub(1);
                }
                ui.add(
                    Slider::new(&mut selected_raw, 0..=latest_raw)
                        .prefix("r")
                        .clamping(SliderClamping::Always),
                );
                if ui
                    .add_enabled(selected_raw < latest_raw, Button::new("Next ▶"))
                    .clicked()
                {
                    selected_raw = (selected_raw + 1).min(latest_raw);
                }
                if ui
                    .add_enabled(selected_raw < latest_raw, Button::new("Latest"))
                    .clicked()
                {
                    selected_raw = latest_raw;
                }
                ui.separator();
                if ui
                    .add_enabled(
                        selected_raw < latest_raw,
                        Button::new(format!("Restore r{selected_raw} as new revision")),
                    )
                    .tooltip_above(
                        "Non-destructive: appends a new RevisionRestored event copying cells from this revision.",
                    )
                    .clicked()
                {
                    restore_requested = true;
                }
                if ui
                    .button(format!("Fork r{selected_raw} as new notebook"))
                    .tooltip_above(
                        "Create a brand-new independent Notebook initialized from this revision.",
                    )
                    .clicked()
                {
                    fork_requested = true;
                }
            });
        });

    let selected = NotebookRevision::new(selected_raw);

    if restore_requested {
        app.notebooks.start(ui, move |store| {
            store.restore_revision(notebook_id, selected, ExecutionOrigin::User)
        });
        return;
    }

    if fork_requested {
        let base_title = app
            .notebooks
            .title_for(notebook_id)
            .unwrap_or("Notebook")
            .to_owned();
        let fork_title = format!("{base_title} (fork r{selected})");
        app.notebooks.start(ui, move |store| {
            store.fork(
                notebook_id,
                Some(selected),
                fork_title,
                ExecutionOrigin::User,
            )
        });
        return;
    }

    ui.add_space(8.0);

    let mut clicked_revision = None;
    let available_width = ui.available_width().max(0.0);
    let event_list_width = (available_width * 0.34)
        .clamp(220.0_f32.min(available_width), 340.0)
        .min(available_width);
    Panel::left(ui.make_persistent_id(("notebook-history-events", notebook_id)))
        .exact_size(event_list_width)
        .resizable(true)
        .frame(Frame::NONE.inner_margin(Margin {
            right: 10,
            ..Margin::ZERO
        }))
        .show(ui, |ui| {
            ui.strong(format!("Revisions ({})", events.len()));
            ui.add_space(4.0);
            ScrollArea::vertical()
                .id_salt(("notebook-history-event-scroll", notebook_id))
                .auto_shrink([false, false])
                .show_rows(ui, 26.0, events.len(), |ui, visible| {
                    for event in &events[visible] {
                        let is_selected = event.revision == selected;
                        let actor_color = match event.actor {
                            ExecutionOrigin::User => Color32::from_rgb(0, 95, 184),
                            ExecutionOrigin::Agent => Color32::from_rgb(107, 63, 160),
                        };
                        let label = format!(
                            "r{} · {} · {}",
                            event.revision,
                            event.actor.label(),
                            event.kind.summary()
                        );
                        let response = ui.add(
                            Button::selectable(
                                is_selected,
                                RichText::new(label).color(if is_selected {
                                    ui.visuals().strong_text_color()
                                } else {
                                    actor_color
                                }),
                            )
                            .truncate()
                            .min_size(Vec2::new(ui.available_width(), 26.0)),
                        );
                        if response
                            .tooltip_above(format!(
                                "r{} at {} by {}\n{}",
                                event.revision,
                                format_timestamp(event.timestamp),
                                event.actor.label(),
                                event.kind.summary()
                            ))
                            .clicked()
                        {
                            clicked_revision = Some(event.revision);
                        }
                    }
                });
        });

    let selected = clicked_revision.unwrap_or(selected);
    if let Some(workspace) = app.notebooks.open.get_mut(&notebook_id) {
        workspace.history_selected_revision = Some(selected);
    }

    // Use one replay slot for the slider. A different revision must never
    // appear under the current selection, even while the worker catches up.
    let version = Id::new((latest_rev, selected, version)).value();
    let history = Arc::clone(&events);
    let snapshot = match load(ui, key.with("preview"), version, Duration::MAX, move |_| {
        NotebookSnapshot::replay(notebook_id, &history, Some(selected)).map(Arc::new)
    }) {
        Ok(Some(snapshot)) => snapshot,
        Ok(None) => {
            ui.weak(format!("Loading revision {selected}..."));
            return;
        }
        Err(error) => {
            let report = capture_gui_failure(error, "Could not load this revision");
            show_diagnostic(ui, &report);
            return;
        }
    };
    let selected_event = events
        .binary_search_by_key(&selected, |event| event.revision)
        .ok()
        .and_then(|index| events.get(index));
    let touched_cell = selected_event.and_then(event_touched_cell);

    // Read-only materialized snapshot preview
    ScrollArea::vertical()
        .id_salt(("notebook-history-preview", notebook_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "Snapshot r{} — {}",
                    snapshot.revision, snapshot.title
                ));
                ui.separator();
                ui.weak(format!("Human: {}", snapshot.human_profile_id));
                ui.weak(format!("Agent: {}", snapshot.agent_profile_id));
                ui.weak(format!("{} cell(s)", snapshot.cells.len()));
            });
            if let Some(event) = selected_event {
                ui.label(
                    RichText::new(format!(
                        "{} by {} at {}",
                        event.kind.summary(),
                        event.actor.label(),
                        format_timestamp(event.timestamp)
                    ))
                    .small()
                    .weak(),
                );
            }
            ui.separator();

            if snapshot.cells.is_empty() {
                ui.weak("No cells at this revision.");
                return;
            }

            for (index, cell) in snapshot.cells.iter().enumerate() {
                let change_badge =
                    touched_cell.and_then(|(cell_id, label)| (cell_id == cell.id).then_some(label));
                let stroke = if change_badge.is_some() {
                    Stroke::new(1.5, ui.visuals().selection.bg_fill)
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke
                };
                Frame::NONE
                    .stroke(stroke)
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(6)
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(format!("#{index}"));
                            ui.weak(cell.kind.to_string());
                            if let Some(name) = &cell.name {
                                ui.monospace(name.as_str());
                            }
                            if cell.kind == NotebookCellKind::Code {
                                ui.weak(format!("· {}", cell.disclosure.label()));
                            }
                            if let Some(badge) = change_badge {
                                ui.colored_label(
                                    Color32::from_rgb(0, 95, 184),
                                    format!("● {badge} at r{}", snapshot.revision),
                                );
                            }
                        });

                        if cell.kind == NotebookCellKind::Markdown {
                            show_markdown(ui, &cell.source);
                        } else {
                            ui.add(
                                Label::new(RichText::new(&cell.source).monospace())
                                    .selectable(true)
                                    .wrap(),
                            );
                        }

                        if !cell.produces_variables.is_empty()
                            || !cell.consumes_variables.is_empty()
                        {
                            ui.horizontal_wrapped(|ui| {
                                if !cell.produces_variables.is_empty() {
                                    ui.weak(format!(
                                        "Produces: {}",
                                        cell.produces_variables.join(", ")
                                    ));
                                }
                                if !cell.consumes_variables.is_empty() {
                                    ui.weak(format!(
                                        "Consumes: {}",
                                        cell.consumes_variables.join(", ")
                                    ));
                                }
                            });
                        }

                        if let Some(summary) = &cell.last_execution {
                            let status = if summary.succeeded {
                                "Succeeded"
                            } else {
                                "Failed"
                            };
                            let mut meta = format!(
                                "Last run: {status} by {} at {}",
                                summary.actor.label(),
                                format_timestamp(summary.executed_at)
                            );
                            if let Some(shape) = &summary.output_shape {
                                meta.push_str(&format!(" · {shape}"));
                            }
                            if let Some(rows) = summary.row_count {
                                meta.push_str(&format!(" ({rows} rows)"));
                            }
                            ui.label(RichText::new(meta).small().weak());
                            if let Some(preview) = &summary.preview {
                                ui.weak("Session preview");
                                ui.add(
                                    Label::new(RichText::new(preview).small().monospace()).wrap(),
                                );
                            }
                            if let Some(error) = &summary.error_summary {
                                ui.colored_label(ui.visuals().error_fg_color, error);
                            }
                        }
                    });
                ui.add_space(6.0);
            }
        });
}

fn event_touched_cell(event: &NotebookEvent) -> Option<(NotebookCellId, &'static str)> {
    match &event.kind {
        NotebookEventKind::CellInserted { cell_id, .. } => Some((*cell_id, "Inserted")),
        NotebookEventKind::CellUpdated { cell_id, .. } => Some((*cell_id, "Updated")),
        NotebookEventKind::CellMoved { cell_id, .. } => Some((*cell_id, "Moved")),
        NotebookEventKind::CellDisclosureChanged { cell_id, .. } => {
            Some((*cell_id, "Disclosure changed"))
        }
        NotebookEventKind::CellExecuted { cell_id, .. } => Some((*cell_id, "Executed")),
        NotebookEventKind::Created { .. }
        | NotebookEventKind::Renamed { .. }
        | NotebookEventKind::ProfileChanged { .. }
        | NotebookEventKind::RuleProfileSelected { .. }
        | NotebookEventKind::CellRemoved { .. }
        | NotebookEventKind::SavedVariableRenamed { .. }
        | NotebookEventKind::SaveVariable { .. }
        | NotebookEventKind::SaveResults { .. }
        | NotebookEventKind::RevisionRestored { .. } => None,
    }
}

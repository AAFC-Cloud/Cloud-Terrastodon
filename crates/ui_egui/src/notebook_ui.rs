use crate::app::MyApp;
use crate::background_load::receive;
use crate::capture_gui_failure::capture_gui_failure;
use crate::icons::page_icon;
use crate::load_state::LoadState;
use crate::notebook_cell::NotebookCell;
use crate::notebook_cell::NotebookCellAction;
use crate::notebook_cell_selection::NotebookCellSelection;
use crate::notebook_history_ui::show_notebook_history;
use crate::notebook_permissions_ui::show_notebook_permissions;
use crate::notebook_registry::NotebookRegistry;
use crate::notebook_row::NotebookRow;
use crate::notebook_run_all::NotebookRunAll;
use crate::notebook_variable_details::NotebookVariableDetails;
use crate::notebook_view::NotebookView;
use crate::notebook_write_grants::NotebookWriteGrants;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::scope_navigation::navigation_tile;
use crate::shell_command_details::ShellCommandDetails;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use crate::sidebar_expansion_toggle::sidebar_vertical_collapse_toggle;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::ShellNotebookCell;
use cloud_terrastodon_shell::agent_chat::ChatChange;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::Context;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Panel;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::vec2;
use std::collections::HashMap;
use teamy_tracing::gui::DiagnosticReportView;

pub(crate) const GROUP_ACCESS_REVIEW_NOTEBOOK: &str =
    include_str!("../assets/group-access-review.notebook.json");

const EXAMPLES: [(&str, &str, &str); 3] = [
    (
        "Group access review",
        "Review group membership and access in Microsoft Entra.",
        GROUP_ACCESS_REVIEW_NOTEBOOK,
    ),
    (
        "Voice reply",
        "Capture a question, generate a reply with Ollama and read it aloud.",
        include_str!("../assets/voice-reply.notebook.json"),
    ),
    (
        "Live voice",
        "Stream microphone transcripts through Ollama and Teamy TTS until you stop the session.",
        include_str!("../assets/live-voice.notebook.json"),
    ),
];

/// Render the top-level Notebooks inventory (`PortalPage::Notebooks`) or global Commands reference.
pub(crate) fn show_notebooks_section(app: &mut MyApp, ui: &mut Ui, page: PortalPage) {
    let awaiting_review = app.agent_chat.awaiting_rule_review_count();
    let rules_label = if awaiting_review == 0 {
        "Rules & Profiles".to_owned()
    } else {
        format!("Rules ({awaiting_review})")
    };
    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    let navigation = if sidebar.collapsed_vertically {
        None
    } else {
        let expanded = sidebar.expanded;
        let navigation = Panel::left(ui.make_persistent_id("notebooks-section-navigation"))
            .exact_size(if expanded { 174.0 } else { 44.0 })
            .resizable(false)
            .frame(Frame::NONE)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                sidebar_expansion_toggle(ui, &mut sidebar.expanded, "notebooks navigation");
                sidebar_vertical_collapse_toggle(
                    ui,
                    &mut sidebar.collapsed_vertically,
                    "notebooks navigation",
                );
                ScrollArea::vertical()
                    .show(ui, |ui| {
                        let mut navigation = None;
                        for (section, title) in [
                            (PortalPage::Notebooks, "Notebooks"),
                            (PortalPage::NotebookExamples, "Examples"),
                            (PortalPage::AgentChatModels, "Models"),
                            (PortalPage::AgentChatTools, rules_label.as_str()),
                            (PortalPage::AgentChatPrompt, "System prompt"),
                            (PortalPage::ShellCommands, "Commands"),
                        ] {
                            if let Some(open) = navigation_tile(
                                ui,
                                title,
                                page_icon(section),
                                section == page,
                                expanded,
                                || PortalTabTarget::Page(section),
                            ) {
                                navigation = Some(open);
                            }
                        }
                        navigation
                    })
                    .inner
            })
            .inner;
        app.tabs.set_pane_resource_navigation(pane, sidebar);
        navigation
    };
    if let Some(navigation) = navigation
        && navigation.apply(app)
    {
        return;
    }
    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| match page {
            PortalPage::NotebookExamples => show_notebook_examples(app, ui),
            PortalPage::ShellCommands => show_commands(app, ui),
            _ => show_notebooks_list(app, ui),
        });
}

fn show_notebook_examples(app: &mut MyApp, ui: &mut Ui) {
    ui.heading("Example notebooks");
    ui.weak("Create an editable copy. Cells run only when you start them.");
    let open_created = app.notebooks.completed(ui);
    eframe::egui::ScrollArea::vertical().show(ui, |ui| {
        for (title, description, source) in EXAMPLES {
            ui.add_space(12.0);
            ui.separator();
            ui.strong(title);
            ui.label(description);
            ui.push_id(title, |ui| {
                if ui
                    .button("Create copy")
                    .on_hover_text(format!("Create a notebook from the {title} template"))
                    .clicked()
                {
                    let title = title.to_string();
                    app.notebooks.start(ui, move |store| {
                        let cells = facet_json::from_str::<Vec<ShellNotebookCell>>(source)?;
                        NotebookRegistry::create(&store, title, cells)
                    });
                }
            });
        }

        ui.add_space(16.0);
        ui.heading("Chat drivers");
        ui.weak("Choose a chat to assign to an editable notebook. The notebook advances it only when you run the cells.");
        let store = app.agent_chat.approval_store().chats();
        for (title, source) in [
            ("Chat driver", include_str!("../assets/agent-driver.notebook.json")),
            ("Pipeline skill", include_str!("../assets/agent-skill.notebook.json")),
            ("Context monitor", include_str!("../assets/agent-monitor.notebook.json")),
        ] {
            ui.menu_button(format!("Create {title} and assign to…"), |ui| {
                let inventory = match crate::agent_chat::load_inventory(ui, app, store.clone()) {
                    Ok(Some(inventory)) => inventory,
                    Ok(None) => {
                        ui.weak("Loading chats...");
                        return;
                    }
                    Err(error) => {
                        app.notebooks.error = Some(capture_gui_failure(error, "Could not list chats"));
                        return;
                    }
                };
                if inventory.rows.is_empty() {
                    ui.weak("Create a chat in Agent Chat first.");
                }
                for status in &inventory.rows {
                    let id = status.chat_id;
                    if ui.button(format!("{} · {id}", status.title)).clicked() {
                        ui.close();
                        let store = store.clone();
                        app.notebooks.start(ui, move |notebooks| {
                            let chat = store.shared_snapshot(id)?;
                            eyre::ensure!(chat.driver.is_none(), "Release the current notebook driver first");
                            let source = source.replace("CHAT_ID", &id.to_string());
                            let cells = facet_json::from_str::<Vec<ShellNotebookCell>>(&source)?;
                            let created = NotebookRegistry::create(&notebooks, title.into(), cells)?;
                            store.append(
                                id,
                                Some(chat.status.revision),
                                ExecutionOrigin::User,
                                ChatChange::Driver(Some(created.id)),
                            )?;
                            Ok(created)
                        });
                        break;
                    }
                }
            });
        }
        if let Some(error) = &app.notebooks.error {
            DiagnosticReportView::new(error).show(ui);
        }
    });
    if let Some(id) = open_created {
        PortalTabOpen::Current(NotebookView::Editor.target(id)).apply(app);
    }
}

fn show_notebooks_list(app: &mut MyApp, ui: &mut Ui) {
    app.notebooks.ensure_summaries_loaded(ui);
    app.agent_chat
        .poll_rules(ui.ctx(), &app.work_tracker, app.executor.cancellation());
    ui.heading("Notebooks");
    ui.weak(
        "Each notebook keeps its event history and uses a rule profile for human and agent commands.",
    );
    ui.add_space(8.0);

    let open_created = app.notebooks.completed(ui);
    ui.horizontal_wrapped(|ui| {
        let title_edit = ui.add(
            TextEdit::singleline(&mut app.notebooks.new_title_draft)
                .hint_text("New notebook title")
                .desired_width(220.0),
        );
        let create_clicked = ui.button("+ Create notebook").clicked()
            || (title_edit.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)));
        if create_clicked {
            let title = std::mem::take(&mut app.notebooks.new_title_draft);
            let title = if title.trim().is_empty() {
                format!("Notebook {}", app.notebooks.summaries.len() + 1)
            } else {
                title
            };
            app.notebooks.start(ui, move |store| {
                NotebookRegistry::create(
                    &store,
                    title,
                    vec![ShellNotebookCell::Code(String::new())],
                )
            });
        }
        ui.separator();
        if ui
            .add(Button::new("Refresh").frame_when_inactive(false))
            .clicked()
        {
            app.notebooks.refresh_summaries();
        }
    });

    if let Some(id) = open_created {
        PortalTabOpen::Current(NotebookView::Editor.target(id)).apply(app);
        return;
    }

    if let Some(error) = &app.notebooks.error {
        ui.collapsing("Notebook store error", |ui| {
            DiagnosticReportView::new(error).show(ui)
        });
    }

    ui.add_space(8.0);
    if app.notebooks.loading_summaries() {
        ui.weak("Loading notebooks...");
        return;
    }
    let Some(decision_log) = app.agent_chat.decision_log(ui) else {
        return;
    };
    let key = Id::new(("notebook-write-grants", app.notebooks.store().directory()));
    let grants = match NotebookWriteGrants::load(
        ui,
        key,
        &app.notebooks.summaries,
        app.notebooks.generation,
        app.agent_chat.rules_generation,
        decision_log,
    ) {
        Ok(LoadState::Loading) => {
            ui.weak("Loading write grants...");
            return;
        }
        Ok(LoadState::Ready(grants) | LoadState::Refreshing(grants)) => Some(grants),
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
            None
        }
    };
    let rows: Vec<NotebookRow> = app
        .notebooks
        .summaries
        .iter()
        .map(|summary| {
            let write_grants = grants
                .as_ref()
                .and_then(|grants| grants.counts.get(&summary.id))
                .copied();
            let session = app
                .notebooks
                .open
                .get(&summary.id)
                .map(|workspace| workspace.session_status())
                .map(|status| {
                    let label = match &status.run {
                        Some(run) if !status.idle => format!(
                            "{} · {}",
                            run.kind.label(),
                            if status.paused {
                                "paused"
                            } else {
                                run.state.label()
                            }
                        ),
                        _ if status.idle => "idle".to_owned(),
                        _ => "pending".to_owned(),
                    };
                    format!(
                        "{label} · PID {} · ~{} KiB",
                        status.host_pid,
                        status
                            .retained_shell_memory
                            .unwrap_or_default()
                            .div_ceil(1024)
                    )
                })
                .unwrap_or_else(|| "not hosted".to_owned());
            NotebookRow::from_summary(
                summary,
                write_grants,
                session,
                app.agent_chat
                    .ready_rules()
                    .map(|policy| policy.active_profile_id()),
            )
        })
        .collect();

    if rows.is_empty() {
        ui.weak("No notebooks yet. Create a notebook above or open Examples to copy a template.");
        return;
    }

    let columns = [
        ReflectedTableColumn::new("Title", "title")
            .with_width(240.0)
            .with_icon(|_, _| Some(page_icon(PortalPage::Notebooks)))
            .with_link("target"),
        ReflectedTableColumn::new("Revision", "revision").with_width(78.0),
        ReflectedTableColumn::new("Cells", "cells").with_width(64.0),
        ReflectedTableColumn::new("Rule profile", "profile").with_width(205.0),
        ReflectedTableColumn::new("Write grants", "write_grants").with_width(96.0),
        ReflectedTableColumn::new("Session", "session").with_width(150.0),
        ReflectedTableColumn::new("Updated", "updated_at").with_width(190.0),
    ];
    if let Some(open) = ReflectedTable::new("notebooks-inventory", &columns)
        .without_selection()
        .with_search_hint("Search notebooks")
        .with_result_count()
        .show_explorable(
            ui,
            &rows,
            |row| Id::new(("notebook-row", &row.title, &row.revision)),
            &mut HashMap::new(),
        )
    {
        open.apply(app);
    }
}

/// Render a single persisted Notebook with resource-style blades.
pub(crate) fn show_notebook(app: &mut MyApp, ui: &mut Ui, id: NotebookId, view: NotebookView) {
    let store = app.notebooks.store().clone();
    // Compile the validated rules while the notebook opens. They stay alive
    // with the Rules & Profiles view. Each run still reloads current policy,
    // checks its revision, and evaluates it with its own caller and decision log.
    app.agent_chat
        .poll_rules(ui.ctx(), &app.work_tracker, app.executor.cancellation());
    app.notebooks.refresh_open(ui, id);
    if !app.notebooks.open.contains_key(&id) {
        if app.notebooks.error.is_none() {
            ui.weak("Opening notebook…");
            return;
        }
        ui.heading("Notebook unavailable");
        if let Some(error) = &app.notebooks.error {
            DiagnosticReportView::new(error).show(ui);
        }
        if ui.link("Back to Notebooks").clicked() {
            PortalTabOpen::Current(PortalTabTarget::Page(PortalPage::Notebooks)).apply(app);
        }
        return;
    }

    let Some(workspace) = app.notebooks.open.get(&id) else {
        return;
    };
    let title = workspace.title.clone();
    let revision = workspace.revision;

    let awaiting_review = app.agent_chat.awaiting_rule_review_count();
    let rules_label = if awaiting_review == 0 {
        "Rules & Profiles".to_owned()
    } else {
        format!("Rules ({awaiting_review})")
    };
    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    let blade_nav = if sidebar.collapsed_vertically {
        None
    } else {
        let expanded = sidebar.expanded;
        let blade_nav = Panel::left(ui.make_persistent_id("notebook-blade-navigation"))
            .exact_size(if expanded { 174.0 } else { 44.0 })
            .resizable(false)
            .frame(Frame::NONE)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                sidebar_expansion_toggle(ui, &mut sidebar.expanded, "notebook blades");
                sidebar_vertical_collapse_toggle(
                    ui,
                    &mut sidebar.collapsed_vertically,
                    "notebook blades",
                );
                ScrollArea::vertical()
                    .show(ui, |ui| {
                        let mut navigation = None;
                        if expanded {
                            Frame::NONE
                                .inner_margin(Margin {
                                    left: 12,
                                    right: 8,
                                    top: 2,
                                    bottom: 6,
                                })
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.add(
                                            Label::new(RichText::new(&title).strong()).truncate(),
                                        )
                                        .on_hover_text(format!("{title} (r{revision})"));
                                        ui.label(
                                            RichText::new(format!("r{revision}"))
                                                .monospace()
                                                .small()
                                                .weak(),
                                        );
                                    });
                                });
                        }
                        for candidate in NotebookView::ALL {
                            if let Some(open) = navigation_tile(
                                ui,
                                candidate.label(),
                                candidate.icon(),
                                candidate == view,
                                expanded,
                                || candidate.target(id),
                            ) {
                                navigation = Some(open);
                            }
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        for (section, label) in [
                            (PortalPage::Notebooks, "All notebooks"),
                            (PortalPage::NotebookExamples, "Examples"),
                            (PortalPage::AgentChatModels, "Models"),
                            (PortalPage::AgentChatTools, rules_label.as_str()),
                            (PortalPage::AgentChatPrompt, "System prompt"),
                            (PortalPage::ShellCommands, "Commands"),
                        ] {
                            if let Some(open) = navigation_tile(
                                ui,
                                label,
                                page_icon(section),
                                false,
                                expanded,
                                || PortalTabTarget::Page(section),
                            ) {
                                navigation = Some(open);
                            }
                        }
                        navigation
                    })
                    .inner
            })
            .inner;
        app.tabs.set_pane_resource_navigation(pane, sidebar);
        blade_nav
    };
    if let Some(navigation) = blade_nav
        && navigation.apply(app)
    {
        return;
    }

    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| {
            let mut refresh = false;
            if let Some(workspace) = app.notebooks.open.get_mut(&id) {
                if view == NotebookView::Editor {
                    ui.horizontal_wrapped(|ui| {
                        let title_edit = ui.add(
                            TextEdit::singleline(&mut workspace.title_draft)
                                .font(FontId::proportional(19.0))
                                .desired_width(280.0),
                        );
                        if title_edit.lost_focus()
                            || (title_edit.has_focus()
                                && ui.input(|input| input.key_pressed(Key::Enter)))
                        {
                            let draft = workspace.title_draft.clone();
                            refresh = workspace.rename(&store, draft);
                        }
                        ui.label(RichText::new(format!("r{revision}")).monospace().weak());
                        if ui.button("Refresh").clicked() {
                            refresh = true;
                        }
                    });
                    ui.separator();
                }
                if let Some(error) = &workspace.last_error {
                    ui.collapsing("Notebook persistence error", |ui| {
                        DiagnosticReportView::new(error).show(ui)
                    });
                }
            }
            if refresh {
                app.notebooks.refresh_summaries();
                ui.ctx().request_repaint();
            }

            match view {
                NotebookView::Editor => show_notebook_editor(app, ui, id),
                NotebookView::Permissions => show_notebook_permissions(app, ui, id),
                NotebookView::History => show_notebook_history(app, ui, id),
                NotebookView::Variables => {
                    if let Some(workspace) = app.notebooks.open.get_mut(&id)
                        && let Some(action) = ui
                            .push_id(("variables", id), |ui| {
                                NotebookVariableDetails::show_variables(
                                    ui,
                                    &mut workspace.variables,
                                    app.egui_config.demo_mode,
                                    app.executor.cancellation(),
                                    |ui, selection| {
                                        app.account_picker.show_account_summary(
                                            ui,
                                            selection,
                                            &app.account_profiles,
                                            app.egui_config.demo_mode,
                                        )
                                    },
                                )
                            })
                            .inner
                    {
                        action.apply(app, ui);
                    }
                }
            }
        });
}

/// Keep executions progressing when a notebook is out of view. UI input and
/// authorization requests remain attached to the originating cell.
pub(crate) fn poll_notebook_runs(app: &mut MyApp, ctx: &Context) {
    let store = app.notebooks.store().clone();
    app.notebooks.poll_stored_variable(ctx);
    let mut changed = false;
    for workspace in app.notebooks.open.values_mut() {
        changed |= workspace.poll_writes();
        if let Some(result) = receive(&mut workspace.permission_change) {
            workspace.permissions_generation = workspace.permissions_generation.wrapping_add(1);
            match result {
                Ok(()) => changed = true,
                Err(error) => {
                    workspace.last_error =
                        Some(capture_gui_failure(error, "Could not save permission"));
                }
            }
        }
        let mut completions = Vec::new();
        for (index, cell) in workspace.cells.iter_mut().enumerate() {
            if !cell.has_task() {
                continue;
            }
            if let Some(completion) = cell.poll_run(&mut workspace.variables) {
                completions.push((index, completion));
            }
            cell.sync_result(workspace.id, &workspace.variables);
            cell.poll_logs(&app.log_capture, app.log_toast_cursor);
            if cell.has_task() {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        for (index, completion) in completions {
            workspace.record_cell_execution(&store, index, completion);
            changed = true;
        }
        let Some(index) = workspace.run_all.poll(&mut workspace.cells) else {
            workspace.remember_finished_run();
            continue;
        };
        workspace.commit_cell_source(&store, index);
        let profile = app
            .agent_chat
            .ready_rules()
            .ok_or_else(|| eyre::eyre!("Notebook rules unavailable"))
            .and_then(|policy| policy.profile(&workspace.human_profile_id));
        let cell = &mut workspace.cells[index];
        let started = (|| {
            let profile = profile?;
            let caller = workspace
                .run_all
                .caller()
                .ok_or_else(|| eyre::eyre!("Missing Notebook run caller"))?
                .clone();
            cell.agent_profile_id = Some(workspace.agent_profile_id.clone());
            let (revision, review) = cell.prepare_scheduled_run(&workspace.variables)?;
            cell.review_caller = review.then(|| caller.clone());

            if !review {
                cell.authorize_and_start(
                    ctx,
                    &workspace.variables,
                    &app.executor.clone().with_caller(caller),
                    &app.work_cache,
                    &app.work_tracker,
                    &workspace.id.to_string(),
                    &profile,
                    app.agent_chat
                        .decision_log
                        .as_ref()
                        .ok_or_else(|| eyre::eyre!("Authorization log unavailable"))?,
                    false,
                )?;
            }
            eyre::Ok(revision)
        })();
        match started {
            Ok(revision) => workspace.run_all.track(cell.cell_uuid, revision),
            Err(error) => {
                cell.error = Some(capture_gui_failure(error, "Run all could not start cell"));
                cell.sync_result(workspace.id, &workspace.variables);
                workspace.run_all.cancel(
                    &mut workspace.cells,
                    format!("Could not start cell {}", index + 1),
                );
            }
        }
        ctx.request_repaint();
    }
    if changed {
        app.notebooks.refresh_summaries();
    }
}

fn show_notebook_editor(app: &mut MyApp, ui: &mut Ui, id: NotebookId) {
    let store = app.notebooks.store().clone();
    let selection_id = ui.make_persistent_id(("cell-selection", id));
    let mut selection = ui
        .data(|data| data.get_temp::<NotebookCellSelection>(selection_id))
        .unwrap_or_default();
    let document_status = ui.make_persistent_id(("notebook-document-status", id));
    let mut status = ui.data(|data| data.get_temp::<String>(document_status));
    let focus_id = ui.make_persistent_id(("notebook-focus-cell", id));
    let mut focus = app
        .notebooks
        .open
        .get_mut(&id)
        .and_then(|workspace| workspace.take_cell_focus(app.tabs.active_id()))
        .or_else(|| ui.data_mut(|data| data.remove_temp::<u64>(focus_id)));

    let mut mutated_store = false;
    let mut manage_profile = false;
    if let Some(workspace) = app.notebooks.open.get_mut(&id) {
        ui.horizontal_wrapped(|ui| {
            let session = workspace.run_all.status(workspace.id);
            let active = session.run.as_ref().is_some_and(|run| !run.is_idle());
            if active {
                let label = if session.paused { "Continue" } else { "Pause" };
                if ui.button(label)
                    .on_hover_text("Hold new launches. Running cells finish first.")
                    .clicked()
                {
                    if session.paused {
                        workspace.run_all.resume();
                    } else {
                        workspace.run_all.pause();
                    }
                }
                if ui.button("Cancel run")
                    .on_hover_text("Cancel the current foreground cell and skip queued cells. Background jobs keep running.")
                    .clicked()
                {
                    workspace.run_all.cancel(&mut workspace.cells, "Cancelled by user");
                }
                if let Some(run) = &session.run {
                    ui.weak(format!(
                        "{} · {} · {} cell(s)",
                        run.kind.label(),
                        if session.paused { "paused" } else { run.state.label() },
                        run.cells.len()
                    ));
                }
            } else {
                let has_code = workspace.cells.iter().any(|cell| !cell.markdown && !cell.source.trim().is_empty());
                if ui.add_enabled(has_code, Button::new("Run all"))
                    .on_hover_text("Run code cells in order. Use | background to continue after a job starts.")
                    .clicked()
                {
                    workspace.remember_finished_run();
                    workspace.run_all.start_run_all_at(&workspace.cells, workspace.revision,CallerPrincipal::Human);
                    ui.ctx().request_repaint();
                }
                match &workspace.run_all {
                    NotebookRunAll::Stopped { reason, .. } => { ui.weak(format!("Run all stopped · {reason}")); }
                    NotebookRunAll::Complete { .. } => { ui.weak("Run all finished"); }
                    _ => {}
                }
            }
            // A background stage can independently suspend for authorization
            // while the foreground cell is waiting at a pause.
            for (index, cell) in workspace.cells.iter().enumerate() {
                let label = if cell.needs_response() {
                    "Waiting for input"
                } else if workspace.run_all.waiting_for(cell) {
                    "Running"
                } else {
                    continue;
                };
                if ui.link(format!("{label} · cell {}", index + 1)).clicked() {
                    focus = Some(cell.id);
                }
            }
            ui.separator();
            if ui
                .add(Button::new("+ Code").frame_when_inactive(false))
                .on_hover_text("Append a shell cell")
                .clicked()
            {
                focus = Some(workspace.add_cell_persisted(&store, false));
                mutated_store = true;
            }
            if ui
                .add(Button::new("+ Markdown").frame_when_inactive(false))
                .on_hover_text("Append a Markdown cell")
                .clicked()
            {
                focus = Some(workspace.add_cell_persisted(&store, true));
                mutated_store = true;
            }
            ui.separator();
            if ui
                .add(Button::new("Copy notebook").frame_when_inactive(false))
                .clicked()
            {
                match facet_json::to_string(&workspace.notebook()) {
                    Ok(document) => {
                        ui.ctx().copy_text(document);
                        status = Some("Copied notebook source".to_owned());
                    }
                    Err(error) => status = Some(format!("{error:#}")),
                }
            }
            if ui
                .add(Button::new("Import notebook").frame_when_inactive(false))
                .clicked()
            {
                workspace.import = Some(String::new());
                status = None;
            }
            if let Some(policy) = app.agent_chat.ready_rules() {
                ui.separator();
                let mut selected = workspace.human_profile_id.clone();
                manage_profile = crate::rule_profile_picker::show_rule_profile_picker(
                    ui, policy, &mut selected,
                );
                if selected != workspace.human_profile_id {
                    mutated_store |= workspace.set_profile(&store, selected);
                }
            }
            ui.menu_button("Append example", |ui| {
            for (title, _, source) in EXAMPLES {
                if ui
                    .add(Button::new(title).frame_when_inactive(false))
                    .on_hover_text(format!("Append the {title} template to this notebook"))
                    .clicked()
                {
                    ui.close();
                    match facet_json::from_str(source) {
                        Ok(cells) => {
                            workspace.append_notebook_persisted(&store, cells);
                            mutated_store = true;
                            status = None;
                        }
                        Err(error) => status = Some(format!("{error:#}")),
                    }
                }
            }
            });
            ui.separator();
            let has_results = workspace.cells.iter().any(|cell| cell.has_result());
            let expand = ui
                .add_enabled(
                    has_results,
                    Button::new("+ Expand all results").frame_when_inactive(false),
                )
                .clicked();
            let collapse = ui
                .add_enabled(
                    has_results,
                    Button::new("- Collapse all results").frame_when_inactive(false),
                )
                .clicked();
            if expand || collapse {
                workspace.set_results_expanded(expand);
            }
            ui.separator();
            if ui
                .add_enabled(
                    workspace.cells.iter().any(|cell| cell.needs_review()),
                    Button::new("Trust all cells").frame_when_inactive(false),
                )
                .on_hover_text(
                    "Trust the current code in this window. Run cells when you're ready.",
                )
                .clicked()
            {
                workspace.trust_all_cells();
            }
            match selection.toolbar(ui, workspace, &store, &mut app.notebooks.cell_clipboard) {
                Ok(changed) => mutated_store |= changed,
                Err(error) => status = Some(format!("Could not transfer cells · {error:#}")),
            }
        });
        if let Some(document) = &mut workspace.import {
            ui.add(
                TextEdit::multiline(document)
                    .hint_text("Paste notebook JSON")
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                if ui.button("Append cells").clicked() {
                    let result = workspace.import.as_deref().map(facet_json::from_str);
                    match result {
                        Some(Ok(cells)) => {
                            workspace.append_notebook_persisted(&store, cells);
                            workspace.import = None;
                            mutated_store = true;
                            status = None;
                        }
                        Some(Err(error)) => status = Some(format!("{error:#}")),
                        None => {}
                    }
                }
                if ui.button("Cancel import").clicked() {
                    workspace.import = None;
                    status = None;
                }
            });
        }
    }

    if let Some(message) = &status {
        ui.label(message);
    }
    ui.data_mut(|data| match status {
        Some(status) => {
            data.insert_temp(document_status, status);
        }
        None => data.remove::<String>(document_status),
    });
    ui.separator();

    if manage_profile {
        PortalTabOpen::Current(PortalTabTarget::Page(PortalPage::AgentChatTools)).apply(app);
        return;
    }
    let Some(decision_log) = app.agent_chat.decision_log(ui) else {
        return;
    };
    let notebook_id_str = id.to_string();
    let mut actions = Vec::new();
    let mut insertion = None;
    let mut dropped_at = None;
    let Some(workspace) = app.notebooks.open.get(&id) else {
        return;
    };
    let Some(policy) = app.agent_chat.ready_rules() else {
        app.agent_chat.show_rules_status(ui);
        return;
    };
    let human_profile = match policy.profile(&workspace.human_profile_id) {
        Ok(profile) => profile,
        Err(error) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Could not load the rule profile · {error:#}"),
            );
            return;
        }
    };

    ScrollArea::vertical()
        .id_salt(("notebook-cells", id))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            const VIEWPORT_OVERSCAN: f32 = 240.0;
            ui.spacing_mut().item_spacing.y = 0.0;
            let content_origin_y = ui.min_rect().top();
            let available_width = ui.available_width();
            let visible_top = viewport.min.y - VIEWPORT_OVERSCAN;
            let visible_bottom = viewport.max.y + VIEWPORT_OVERSCAN;
            let Some(workspace) = app.notebooks.open.get_mut(&id) else {
                return;
            };
            let total = workspace.cells.len();
            let mut rects = Vec::with_capacity(total);
            let batch_running = workspace.run_all.running();
            for (index, cell) in workspace.cells.iter_mut().enumerate() {
                cell.agent_profile_id = Some(workspace.agent_profile_id.clone());
                if let Some(markdown) = ui
                    .push_id(("insert-above", cell.id), |ui| {
                        show_cell_insertion(ui, false, selection.is_dragging())
                    })
                    .inner
                {
                    insertion = Some((index, markdown));
                }
                let row = ui.push_id(cell.id, |ui| {
                    cell.poll_logs(&app.log_capture, app.log_toast_cursor);
                    let cell_top = ui.next_widget_position().y - content_origin_y;
                    let editor_id = ui.make_persistent_id("shell-cell-editor");
                    let has_focus =
                        focus == Some(cell.id) || ui.memory(|memory| memory.has_focus(editor_id));
                    if let Some(height) =
                        cell.culled_height(available_width, app.egui_config.demo_mode, has_focus)
                        && (cell_top + height < visible_top || cell_top > visible_bottom)
                    {
                        ui.allocate_space(vec2(available_width, height));
                    } else if let Some(cell_action) = cell.show(
                        ui,
                        &mut workspace.variables,
                        &app.executor,
                        &app.work_cache,
                        &app.work_tracker,
                        &notebook_id_str,
                        &human_profile,
                        &decision_log,
                        focus == Some(cell.id),
                        selection.ids.contains(&cell.cell_uuid),
                        index,
                        batch_running,
                        app.egui_config.demo_mode,
                        |ui, selection| {
                            app.account_picker.show_account_summary(
                                ui,
                                selection,
                                &app.account_profiles,
                                app.egui_config.demo_mode,
                            )
                        },
                    ) {
                        actions.push((index, cell_action));
                    }
                });
                rects.push(row.response.rect);
            }
            if let Some(markdown) = ui
                .push_id("insert-at-end", |ui| {
                    show_cell_insertion(ui, total == 0, selection.is_dragging())
                })
                .inner
            {
                insertion = Some((total, markdown));
            }
            dropped_at = selection.drop_target(ui, &rects);
            // Leave enough room to scroll the last editor up even while its output is cleared.
            ui.add_space((viewport.height() - 64.0).max(0.0));
        });

    // Changing selection can also commit the editor that lost focus. Apply
    // both actions, working backwards so removals preserve earlier indices.
    let mut next_focus = None;
    for (index, action) in actions.into_iter().rev() {
        next_focus = match action {
            NotebookCellAction::BeginDrag(gutter) => {
                if let Some(workspace) = app.notebooks.open.get_mut(&id) {
                    workspace.commit_cell_source(&store, index);
                    selection.begin_drag(&workspace.cells, index, gutter);
                    ui.ctx().request_repaint();
                }
                None
            }
            NotebookCellAction::RunAbove | NotebookCellAction::RunFromHere => {
                if let Some(workspace) = app.notebooks.open.get_mut(&id)
                    && !workspace.run_all.running()
                {
                    workspace.commit_cell_source(&store, index);
                    workspace.remember_finished_run();
                    let range = if matches!(action, NotebookCellAction::RunAbove) {
                        &workspace.cells[..index]
                    } else {
                        &workspace.cells[index..]
                    };
                    if range
                        .iter()
                        .any(|cell| !cell.markdown && !cell.source.trim().is_empty())
                    {
                        workspace.run_all.start_run_all_at(
                            range,
                            workspace.revision,
                            CallerPrincipal::Human,
                        );
                        ui.ctx().request_repaint();
                    }
                }
                None
            }
            NotebookCellAction::Select(modifiers, gutter) => {
                if let Some(workspace) = app.notebooks.open.get_mut(&id) {
                    workspace.commit_cell_source(&store, index);
                    selection.select(&workspace.cells, index, modifiers, gutter);
                    ui.ctx().request_repaint();
                }
                None
            }
            NotebookCellAction::Advance => {
                mutated_store = true;
                app.notebooks.open.get_mut(&id).map(|workspace| {
                    workspace.commit_cell_source(&store, index);
                    workspace.next_cell_or_append_persisted(&store, index)
                })
            }
            NotebookCellAction::Remove => {
                mutated_store = true;
                app.notebooks
                    .open
                    .get_mut(&id)
                    .and_then(|workspace| workspace.remove_cell_persisted(&store, index))
            }
            NotebookCellAction::DisclosureChanged(disclosure) => {
                mutated_store = true;
                if let Some(workspace) = app.notebooks.open.get_mut(&id) {
                    workspace.record_cell_disclosure(&store, index, disclosure);
                }
                None
            }
            NotebookCellAction::SourceCommitted => {
                mutated_store = true;
                if let Some(workspace) = app.notebooks.open.get_mut(&id) {
                    workspace.commit_cell_source(&store, index);
                }
                None
            }
            NotebookCellAction::Output(action) => {
                action.apply(app, ui);
                None
            }
        }
        .or(next_focus);
    }
    if let Some(gap) = dropped_at
        && let Some(workspace) = app.notebooks.open.get_mut(&id)
    {
        mutated_store |= workspace.move_cells_to(&store, &selection.ids, gap);
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(selection_id, selection));
    if let Some((index, markdown)) = insertion {
        mutated_store = true;
        next_focus = app
            .notebooks
            .open
            .get_mut(&id)
            .map(|workspace| workspace.insert_cell_persisted(&store, index, markdown));
    }

    if mutated_store {
        app.notebooks.refresh_summaries();
    }

    if let Some(cell_id) = next_focus {
        ui.data_mut(|data| data.insert_temp(focus_id, cell_id));
        ui.ctx().request_repaint();
    }
}

/// Keep each gap the same size when its insertion controls appear.
fn show_cell_insertion(ui: &mut Ui, empty: bool, dragging: bool) -> Option<bool> {
    const GAP_HEIGHT: f32 = 30.0;
    const BUTTON_SPACING: f32 = 6.0;
    let (gap, _) = ui.allocate_exact_size(vec2(ui.available_width(), GAP_HEIGHT), Sense::hover());
    if dragging || ui.ctx().dragged_id().is_some() || (!empty && !ui.rect_contains_pointer(gap)) {
        return None;
    }
    // Keep the insertion targets clear of the floating cell toolbar.
    let gap = if empty {
        gap
    } else if NotebookCell::toolbar_on_left(ui) {
        gap.with_min_x(
            (gap.left() + NotebookCell::TOOLBAR_LEFT + NotebookCell::TOOLBAR_WIDTH + 5.0)
                .min(gap.right()),
        )
    } else {
        gap.with_max_x((gap.right() - NotebookCell::TOOLBAR_WIDTH - 10.0).max(gap.left()))
    };
    if gap.width() < 60.0 || (!empty && !ui.rect_contains_pointer(gap)) {
        return None;
    }
    let (code, markdown) = if gap.width() < 170.0 {
        ("+ C", "+ M")
    } else {
        ("+ Code", "+ Markdown")
    };
    let button_width = ((gap.width() - 2.0 * BUTTON_SPACING) / 2.0).clamp(0.0, 104.0);
    let controls = Rect::from_center_size(
        gap.center(),
        vec2(2.0 * button_width + BUTTON_SPACING, 23.0),
    );
    if controls.left() > gap.left() + BUTTON_SPACING {
        let stroke = Stroke::new(1.0, ui.visuals().selection.bg_fill);
        ui.painter().hline(
            gap.left()..=controls.left() - BUTTON_SPACING,
            gap.center().y,
            stroke,
        );
        ui.painter().hline(
            controls.right() + BUTTON_SPACING..=gap.right(),
            gap.center().y,
            stroke,
        );
    }
    let mut toolbar = ui.new_child(
        UiBuilder::new()
            .max_rect(controls)
            .layout(Layout::left_to_right(Align::Center)),
    );
    toolbar.spacing_mut().item_spacing.x = BUTTON_SPACING;
    let button_size = vec2(button_width, controls.height());
    if toolbar
        .add_sized(button_size, Button::new(code).truncate())
        .on_hover_text("Insert a shell cell here")
        .clicked()
    {
        return Some(false);
    }
    if toolbar
        .add_sized(button_size, Button::new(markdown).truncate())
        .on_hover_text("Insert a Markdown cell here")
        .clicked()
    {
        return Some(true);
    }
    None
}

#[test]
fn dragging_cells_hides_insertion_actions_without_moving_neighbors() {
    use eframe::egui::Event;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use eframe::egui::pos2;

    let ctx = Context::default();
    let render = |dragging| {
        let mut end = 0.0;
        let mut frame = ctx.run_ui(
            RawInput {
                events: vec![Event::PointerMoved(pos2(120.0, 20.0))],
                ..Default::default()
            },
            |ui| {
                show_cell_insertion(ui, false, dragging);
                end = ui.cursor().top();
            },
        );
        frame.textures_delta.clear();
        (
            end,
            frame
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "+ Code")),
        )
    };
    let (height, visible) = render(false);
    assert!(visible);
    assert_eq!(render(true), (height, false));
    assert_eq!(render(false), (height, true));
}

fn show_commands(app: &mut MyApp, ui: &mut Ui) {
    ui.heading("Shell commands");
    if ui.link("Rules & Profiles").clicked() {
        PortalTabOpen::Current(PortalTabTarget::Page(PortalPage::AgentChatTools)).apply(app);
    }
    if let Some(open) = ShellCommandDetails::show_catalogue(
        ui,
        app.mods.snapshot.as_ref(),
        app.executor.cancellation(),
    ) {
        open.apply(app);
    }
}

use crate::app::MyApp;
use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_shell_cell::PortalShellCellAction;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_value::ReflectedValue;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CloudTerrastodonShellContext;
use cloud_terrastodon_shell::ShellVariables;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::Frame;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Panel;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::vec2;

pub(crate) const GROUP_ACCESS_REVIEW_NOTEBOOK: &str =
    include_str!("../assets/group-access-review.notebook.json");

pub(crate) fn show_portal_shell(app: &mut MyApp, ui: &mut Ui, page: PortalPage) {
    let expanded = &mut app.resource_navigation_expanded;
    let navigation = Panel::left(ui.make_persistent_id("shell-navigation"))
        .exact_size(if *expanded { 174.0 } else { 44.0 })
        .resizable(false)
        .frame(Frame::NONE)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            sidebar_expansion_toggle(ui, expanded, "shell navigation");
            let mut navigation = None;
            for (section, title) in [
                (PortalPage::Shell, "Notebook"),
                (PortalPage::ShellVariables, "Variables"),
                (PortalPage::ShellCommands, "Commands"),
            ] {
                if let Some(open) = navigation_tile(
                    ui,
                    title,
                    page_icon(section),
                    section == page,
                    *expanded,
                    || PortalTabTarget::Page(section),
                ) {
                    navigation = Some(open);
                }
            }
            navigation
        })
        .inner;
    if let Some(navigation) = navigation
        && navigation.apply(app)
    {
        return;
    }
    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
        .show(ui, |ui| match page {
            PortalPage::ShellVariables => show_variables(ui, &mut app.shell.variables),
            PortalPage::ShellCommands => show_commands(app, ui),
            _ => show_notebook(app, ui),
        });
}

fn show_notebook(app: &mut MyApp, ui: &mut Ui) {
    ui.heading("Shell notebook");
    let document_status = ui.make_persistent_id("notebook-document-status");
    let mut status = ui.data(|data| data.get_temp::<String>(document_status));
    let focus_id = ui.make_persistent_id("notebook-focus-cell");
    let mut focus = app
        .shell
        .take_cell_focus(app.tabs.active_id())
        .or_else(|| ui.data_mut(|data| data.remove_temp::<u64>(focus_id)));
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(Button::new("+ Code").frame_when_inactive(false))
            .on_hover_text("Append a shell cell")
            .clicked()
        {
            focus = Some(app.shell.add_cell(false));
        }
        if ui
            .add(Button::new("+ Markdown").frame_when_inactive(false))
            .on_hover_text("Append a Markdown cell")
            .clicked()
        {
            focus = Some(app.shell.add_cell(true));
        }
        ui.separator();
        if ui
            .add(Button::new("Copy notebook").frame_when_inactive(false))
            .clicked()
        {
            match facet_json::to_string(&app.shell.notebook()) {
                Ok(document) => {
                    ui.ctx().copy_text(document);
                    status = Some("Copied notebook source".to_owned());
                }
                Err(error) => status = Some(error.to_string()),
            }
        }
        if ui
            .add(Button::new("Import notebook").frame_when_inactive(false))
            .clicked()
        {
            app.shell.import = Some(String::new());
            status = None;
        }
        if ui
            .add(Button::new("Group access review").frame_when_inactive(false))
            .on_hover_text("Append a notebook for comparing a work item's expected users with direct group access")
            .clicked()
        {
            match facet_json::from_str(GROUP_ACCESS_REVIEW_NOTEBOOK) {
                Ok(cells) => {
                    app.shell.append_notebook(cells);
                    status = None;
                }
                Err(error) => status = Some(error.to_string()),
            }
        }
        ui.separator();
        let has_results = app.shell.cells.iter().any(|cell| cell.has_result());
        let expand = ui
            .add_enabled(has_results, Button::new("+ Expand all results").frame_when_inactive(false))
            .clicked();
        let collapse = ui
            .add_enabled(has_results, Button::new("- Collapse all results").frame_when_inactive(false))
            .clicked();
        if expand || collapse {
            app.shell.set_results_expanded(expand);
        }
        ui.separator();
        if ui
            .add_enabled(
                app.shell.cells.iter().any(|cell| cell.needs_review()),
                Button::new("Trust all cells").frame_when_inactive(false),
            )
            .on_hover_text("Trust the current code in this window. Run cells when you're ready.")
            .clicked()
        {
            app.shell.trust_all_cells();
        }
    });
    if let Some(document) = &mut app.shell.import {
        ui.add(
            TextEdit::multiline(document)
                .hint_text("Paste notebook JSON")
                .desired_width(f32::INFINITY),
        );
        ui.horizontal(|ui| {
            if ui.button("Append cells").clicked() {
                let result = app.shell.import.as_deref().map(facet_json::from_str);
                match result {
                    Some(Ok(cells)) => {
                        app.shell.append_notebook(cells);
                        app.shell.import = None;
                        status = None;
                    }
                    Some(Err(error)) => status = Some(error.to_string()),
                    None => {}
                }
            }
            if ui.button("Cancel import").clicked() {
                app.shell.import = None;
                status = None;
            }
        });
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
    let decision_log = app.agent_chat.decision_log();
    let human_profile = app.shell.resolved_human_profile();
    let notebook_id = app.shell.notebook_id.clone();
    let mut action = None;
    let mut insertion = None;
    ScrollArea::vertical()
        .id_salt("shell-cells")
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            const VIEWPORT_OVERSCAN: f32 = 240.0;
            ui.spacing_mut().item_spacing.y = 0.0;
            let content_origin_y = ui.min_rect().top();
            let available_width = ui.available_width();
            let visible_top = viewport.min.y - VIEWPORT_OVERSCAN;
            let visible_bottom = viewport.max.y + VIEWPORT_OVERSCAN;
            let total = app.shell.cells.len();
            for (index, cell) in app.shell.cells.iter_mut().enumerate() {
                if let Some(markdown) = ui
                    .push_id(("insert-above", cell.id), |ui| {
                        show_cell_insertion(ui, false)
                    })
                    .inner
                {
                    insertion = Some((index, markdown));
                }
                ui.push_id(cell.id, |ui| {
                    cell.poll_run(&mut app.shell.variables);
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
                        &mut app.shell.variables,
                        &app.executor,
                        &app.work_cache,
                        &app.work_tracker,
                        &notebook_id,
                        &human_profile,
                        &decision_log,
                        focus == Some(cell.id),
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
                        action = Some((index, cell_action));
                    }
                });
            }
            if let Some(markdown) = ui
                .push_id("insert-at-end", |ui| show_cell_insertion(ui, total == 0))
                .inner
            {
                insertion = Some((total, markdown));
            }
            // Leave enough room to scroll the last editor up even while its output is cleared.
            ui.add_space((viewport.height() - 64.0).max(0.0));
        });
    let next_focus = if let Some((index, markdown)) = insertion {
        Some(app.shell.insert_cell(index, markdown))
    } else {
        match action {
            Some((index, PortalShellCellAction::Advance)) => {
                Some(app.shell.next_cell_or_append(index))
            }
            Some((index, PortalShellCellAction::Remove)) => {
                app.shell.cells.remove(index);
                app.shell
                    .cells
                    .get(index)
                    .or_else(|| app.shell.cells.last())
                    .map(|cell| cell.id)
            }
            Some((_, PortalShellCellAction::OpenDirectory(open))) => {
                open.apply(app);
                None
            }
            Some((
                _,
                PortalShellCellAction::OpenAccount {
                    authentication,
                    reauthenticate,
                    background,
                },
            )) => {
                app.open_account_sign_in_page(authentication, reauthenticate, background);
                None
            }
            Some((_, PortalShellCellAction::StartAccountSignIn { status_id, sign_in })) => {
                match app.start_notebook_account_sign_in(sign_in, ui.ctx()) {
                    Ok(()) => ui.data_mut(|data| data.remove::<String>(status_id)),
                    Err(message) => {
                        ui.data_mut(|data| data.insert_temp(status_id, message.to_owned()));
                    }
                }
                None
            }
            None => None,
        }
    };
    if let Some(id) = next_focus {
        ui.data_mut(|data| data.insert_temp(focus_id, id));
        ui.ctx().request_repaint();
    }
}

/// Keep each gap the same size when its insertion controls appear.
fn show_cell_insertion(ui: &mut Ui, empty: bool) -> Option<bool> {
    const GAP_HEIGHT: f32 = 30.0;
    const BUTTON_SPACING: f32 = 6.0;
    let (gap, _) = ui.allocate_exact_size(vec2(ui.available_width(), GAP_HEIGHT), Sense::hover());
    if !empty && !ui.rect_contains_pointer(gap) {
        return None;
    }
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
        .add_sized(button_size, Button::new("+ Code").truncate())
        .on_hover_text("Insert a shell cell here")
        .clicked()
    {
        return Some(false);
    }
    if toolbar
        .add_sized(button_size, Button::new("+ Markdown").truncate())
        .on_hover_text("Insert a Markdown cell here")
        .clicked()
    {
        return Some(true);
    }
    None
}

fn show_variables(ui: &mut Ui, variables: &mut ShellVariables) {
    ui.heading("Variables");
    let mut rename = None;
    let mut remove = None;
    let mut error = ui.data(|data| data.get_temp::<String>(ui.id().with("variable-error")));
    ScrollArea::vertical().show(ui, |ui| {
        for (name, value) in variables.iter() {
            ui.push_id(name, |ui| {
                let id = ui.id().with("variable-rename");
                let mut draft = ui
                    .data(|data| data.get_temp::<String>(id))
                    .unwrap_or_else(|| name.to_owned());
                ui.horizontal(|ui| {
                    if ui.text_edit_singleline(&mut draft).changed() {
                        ui.data_mut(|data| data.insert_temp(id, draft.clone()));
                    }
                    if ui
                        .add_enabled(name != draft, eframe::egui::Button::new("Rename"))
                        .clicked()
                    {
                        rename = Some((name.to_owned(), draft));
                    }
                    if ui.button("Remove").clicked() {
                        remove = Some(name.to_owned());
                    }
                });
                if let Some(peek) = value.peek_facet() {
                    ui.collapsing(peek.shape().to_string(), |ui| {
                        ReflectedValue::from_peek(peek).show(ui)
                    });
                }
            });
        }
    });
    if let Some((old, name)) = rename {
        error = variables
            .rename(&old, &name)
            .err()
            .map(|error| error.to_string());
    }
    if let Some(name) = remove {
        variables.remove(&name);
        error = None;
    }
    if let Some(message) = &error {
        ui.label(message);
    }
    let id = ui.id().with("variable-error");
    ui.data_mut(|data| match error {
        Some(error) => {
            data.insert_temp(id, error);
        }
        None => data.remove::<String>(id),
    });
}

fn show_commands(app: &mut MyApp, ui: &mut Ui) {
    ui.heading("Shell commands");
    if ui.link("Agent Chat approval rules").clicked() {
        PortalTabOpen::Current(PortalTabTarget::Page(PortalPage::AgentChatTools)).apply(app);
    }
    match AgentShellCommand::catalogue_for_context(&CloudTerrastodonShellContext::notebook()) {
        Ok(commands) => {
            ScrollArea::vertical().show(ui, |ui| {
                for command in commands
                    .into_iter()
                    .filter(|command| !command.name.starts_with("tool-result "))
                {
                    ui.monospace(command.display_name());
                    ui.label(&command.description);
                }
            });
        }
        Err(error) => {
            ui.label(error.to_string());
        }
    }
}

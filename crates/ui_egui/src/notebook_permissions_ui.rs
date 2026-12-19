use crate::app::MyApp;
use crate::background_load::launch;
use crate::background_load::load_with_activity;
use crate::inventory_table::show_inventory_result_count;
use crate::inventory_table::show_inventory_table;
use crate::load_state::LoadState;
use crate::notebook_permissions_cache::NotebookPermissionsCache;
use crate::notebook_permissions_row::NotebookPermissionsRow;
use crate::notebook_permissions_sort::NotebookPermissionsSort;
use crate::notebook_permissions_sort_column::NotebookPermissionsSortColumn;
use crate::portal_page::PortalPage;
use crate::portal_search::portal_search;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::NotebookId;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::Ui;
use egui_extras::Column;
use jiff::Timestamp;
use std::sync::Arc;
use std::time::Duration;

/// Render the Permissions blade for one persisted Notebook.
pub(crate) fn show_notebook_permissions(app: &mut MyApp, ui: &mut Ui, notebook_id: NotebookId) {
    let store = app.notebooks.store().clone();
    let Some(decision_log) = app.agent_chat.decision_log(ui) else {
        return;
    };
    let scope = app.executor.cancellation().clone();

    let (
        mut human_profile_id,
        mut agent_profile_id,
        mut sort,
        mut search,
        mut write_only,
        mut granted_only,
    ) = {
        let Some(workspace) = app.notebooks.open.get_mut(&notebook_id) else {
            ui.label("Notebook could not be loaded.");
            return;
        };
        (
            workspace.human_profile_id.clone(),
            workspace.agent_profile_id.clone(),
            workspace.permissions_sort,
            workspace.permissions_search.clone(),
            workspace.permissions_write_only,
            workspace.permissions_granted_only,
        )
    };

    let (human_profiles, agent_profiles) = match CommandProfile::built_in_human_profiles()
        .and_then(|human| Ok((human, CommandProfile::built_in_agent_profiles()?)))
    {
        Ok(profiles) => profiles,
        Err(error) => {
            ui.label(format!("Could not load profiles: {error:#}"));
            return;
        }
    };

    let mut open_global_rules = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong("Human profile:");
        let human_label = human_profiles
            .iter()
            .find(|profile| profile.id == human_profile_id)
            .map_or(human_profile_id.as_str(), |profile| profile.name.as_str());
        ComboBox::from_id_salt(("notebook-human-profile", notebook_id))
            .selected_text(human_label)
            .show_ui(ui, |ui| {
                for profile in &human_profiles {
                    ui.selectable_value(&mut human_profile_id, profile.id.clone(), &profile.name);
                }
            });

        ui.separator();
        ui.strong("Agent profile:");
        let agent_label = agent_profiles
            .iter()
            .find(|profile| profile.id == agent_profile_id)
            .map_or(agent_profile_id.as_str(), |profile| profile.name.as_str());
        ComboBox::from_id_salt(("notebook-agent-profile", notebook_id))
            .selected_text(agent_label)
            .show_ui(ui, |ui| {
                for profile in &agent_profiles {
                    ui.selectable_value(&mut agent_profile_id, profile.id.clone(), &profile.name);
                }
            });

        ui.separator();
        if ui
            .add(Button::new("Global Rules & Profiles").frame_when_inactive(false))
            .clicked()
        {
            open_global_rules = true;
        }
    });

    if open_global_rules {
        PortalTabOpen::Current(PortalTabTarget::Page(PortalPage::AgentChatTools)).apply(app);
        return;
    }

    let mut profiles_changed = false;
    if let Some(workspace) = app.notebooks.open.get_mut(&notebook_id) {
        if workspace.set_profile(&store, ExecutionOrigin::User, human_profile_id.clone()) {
            profiles_changed = true;
        }
        if workspace.set_profile(&store, ExecutionOrigin::Agent, agent_profile_id.clone()) {
            profiles_changed = true;
        }
    }
    if profiles_changed {
        app.notebooks.refresh_summaries();
    }

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        portal_search(
            ui,
            &mut search,
            "Filter commands, source, or principal",
            260.0,
        );
        ui.checkbox(&mut write_only, "Writes only");
        ui.checkbox(&mut granted_only, "Granted only");
        ui.weak("Human and agent grants are separate.");
    });
    ui.add_space(6.0);

    let now = Timestamp::now();
    let Some(workspace) = app.notebooks.open.get_mut(&notebook_id) else {
        ui.label("Notebook could not be loaded.");
        return;
    };
    workspace.permissions_search.clone_from(&search);
    workspace.permissions_write_only = write_only;
    workspace.permissions_granted_only = granted_only;
    let key = Id::new(("notebook-permissions", store.notebook_path(notebook_id)));
    let rules_generation = app.agent_chat.rules_generation;
    let version = key
        .with((
            workspace.permissions_generation,
            rules_generation,
            &human_profile_id,
            &agent_profile_id,
            &search,
            write_only,
            granted_only,
            sort,
        ))
        .value();
    let log = decision_log.clone();
    let previous = workspace.permissions_cache.clone();
    let expired = previous
        .as_ref()
        .and_then(|cache| cache.next_expiry)
        .is_some_and(|expiry| expiry <= now);
    let interval = if expired {
        Duration::ZERO
    } else {
        Duration::from_secs(1)
    };
    let loaded = load_with_activity(
        ui,
        key,
        version,
        interval,
        None,
        move |current: Option<Arc<NotebookPermissionsCache>>| {
            // A new filter can reuse the previous catalogue even when its
            // visible rows changed. All log access stays on the worker.
            let mut cache = current
                .or(previous)
                .map(Arc::unwrap_or_clone)
                .unwrap_or_default();
            cache
                .refresh(
                    notebook_id,
                    &human_profile_id,
                    &agent_profile_id,
                    &log,
                    rules_generation,
                    Timestamp::now(),
                    &scope,
                    &search,
                    write_only,
                    granted_only,
                    sort,
                )
                .inspect_err(|error| {
                    tracing::warn!(
                        %notebook_id,
                        error = %format!("{error:#}"),
                        "Could not load permissions"
                    );
                })?;
            Ok(Arc::new(cache))
        },
    );
    let (cache, refreshing) = match loaded {
        Ok(LoadState::Ready(cache)) => (cache, false),
        Ok(LoadState::Refreshing(cache)) => (cache, true),
        Ok(LoadState::Loading) => {
            ui.weak("Loading notebook permissions...");
            return;
        }
        Err(error) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Could not load permissions: {error:#}"),
            );
            if ui.button("Retry").clicked() {
                workspace.permissions_generation = workspace.permissions_generation.wrapping_add(1);
                ui.ctx().request_repaint();
            }
            return;
        }
    };
    workspace.permissions_cache = Some(cache.clone());
    if let Some(expiry) = cache.next_expiry
        && expiry > now
    {
        ui.ctx()
            .request_repaint_after(expiry.duration_since(now).unsigned_abs());
    }
    let saving = workspace.permission_change.is_some();
    let can_change = !saving && !refreshing && cache.next_expiry.is_none_or(|expiry| expiry > now);
    let visible_count = cache.visible_rows().len();

    show_inventory_result_count(
        ui,
        ("notebook-permissions", notebook_id),
        visible_count,
        cache.total_rows(),
    );

    let mut grant_row_index = None;
    let mut revoke_id = None;
    ui.horizontal(|ui| {
        ui.menu_button("Running jobs by permit", |ui| {
            if cache.running.is_empty() {
                ui.weak("No running jobs using grants");
            }
            for permit in &cache.running {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} · {}", permit.operation, permit.scope))
                        .on_hover_text(permit.permit_id.to_string());
                    if ui
                        .add_enabled(can_change, Button::new("Revoke and cancel"))
                        .clicked()
                    {
                        revoke_id = Some((permit.permit_id, true));
                        ui.close();
                    }
                });
            }
        });
        if saving {
            ui.weak("Saving...");
        } else if !can_change {
            ui.weak("Updating permissions...");
        }
    });
    show_inventory_table(ui, |table| {
        table
            .id_salt(("notebook-permissions-actions-first", notebook_id))
            .column(Column::initial(132.0).at_least(96.0).clip(true))
            .column(Column::initial(78.0).at_least(64.0).clip(true))
            .column(Column::initial(84.0).at_least(68.0).clip(true))
            .column(Column::initial(78.0).at_least(64.0).clip(true))
            .column(Column::initial(220.0).at_least(120.0).clip(true))
            .column(Column::remainder().at_least(180.0).clip(true))
            .header(28.0, |mut header| {
                header.col(|ui| {
                    ui.strong("Action");
                });
                header.col(|ui| {
                    sort_header(
                        ui,
                        &mut sort,
                        NotebookPermissionsSortColumn::Effect,
                        "Effect",
                    );
                });
                header.col(|ui| {
                    sort_header(
                        ui,
                        &mut sort,
                        NotebookPermissionsSortColumn::Granted,
                        "Status",
                    );
                });
                header.col(|ui| {
                    sort_header(
                        ui,
                        &mut sort,
                        NotebookPermissionsSortColumn::Principal,
                        "Principal",
                    );
                });
                header.col(|ui| {
                    sort_header(
                        ui,
                        &mut sort,
                        NotebookPermissionsSortColumn::Source,
                        "Source",
                    );
                });
                header.col(|ui| {
                    sort_header(
                        ui,
                        &mut sort,
                        NotebookPermissionsSortColumn::Command,
                        "Command",
                    );
                });
            })
            .body(|body| {
                body.rows(28.0, visible_count, |mut row_ui| {
                    let visible_index = row_ui.index();
                    let Some(&row_index) = cache.visible_rows().get(visible_index) else {
                        return;
                    };
                    let Some(row) = cache.row(row_index) else {
                        return;
                    };
                    row_ui.col(|ui| {
                        if !can_change || revoke_id.is_some() || grant_row_index.is_some() {
                            ui.disable();
                        }
                        if let Some(permit_id) = row.permit_id {
                            ui.menu_button("Revoke", |ui| {
                                if ui
                                    .add_enabled(can_change, Button::new("Revoke for future calls"))
                                    .clicked()
                                {
                                    revoke_id = Some((permit_id, false));
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        can_change,
                                        Button::new("Revoke and cancel running jobs"),
                                    )
                                    .clicked()
                                {
                                    revoke_id = Some((permit_id, true));
                                    ui.close();
                                }
                            });
                        } else if !row.granted {
                            if ui
                                .add(
                                    Button::new(format!("Grant ({})", row.principal.label()))
                                        .frame_when_inactive(false),
                                )
                                .on_hover_text(format!(
                                    "Grant `{}` for {} in this Notebook only.",
                                    row.command_name,
                                    row.principal.label()
                                ))
                                .clicked()
                            {
                                grant_row_index = Some(row_index);
                            }
                        } else {
                            ui.weak("—");
                        }
                    });
                    row_ui.col(|ui| {
                        let color = if row.is_write {
                            Color32::from_rgb(164, 38, 44)
                        } else {
                            Color32::from_rgb(16, 124, 16)
                        };
                        ui.label(RichText::new(row.effect_label).strong().color(color));
                    });
                    row_ui.col(|ui| {
                        let color = if row.granted && row.is_write {
                            Color32::from_rgb(164, 38, 44)
                        } else if row.granted {
                            Color32::from_rgb(16, 124, 16)
                        } else if row.denied {
                            Color32::from_rgb(121, 77, 0)
                        } else {
                            ui.visuals().weak_text_color()
                        };
                        ui.label(RichText::new(row.status_label).color(color));
                    });
                    row_ui.col(|ui| {
                        let color = match row.principal {
                            ExecutionOrigin::User => Color32::from_rgb(0, 95, 184),
                            ExecutionOrigin::Agent => Color32::from_rgb(107, 63, 160),
                        };
                        ui.label(RichText::new(row.principal.label()).strong().color(color));
                    });
                    row_ui.col(|ui| {
                        let text = if row.uses > 0 {
                            format!("{} ({} uses)", row.source_label, row.uses)
                        } else {
                            row.source_label.clone()
                        };
                        ui.add(Label::new(text).truncate())
                            .on_hover_text(&row.source_label);
                    });
                    row_ui.col(|ui| {
                        ui.add(Label::new(RichText::new(&row.display_name).monospace()).truncate())
                            .on_hover_text(&row.description);
                    });
                });
            });
    });

    if let Some(index) = grant_row_index
        && let Some(row) = cache.row(index).cloned()
    {
        workspace.permission_change = Some(launch(ui, move || {
            row.grant_in_notebook(&decision_log, notebook_id)
        }));
    } else if let Some((permit_id, cancel)) = revoke_id {
        workspace.permission_change = Some(launch(ui, move || {
            decision_log.revoke_with_cancellation(
                permit_id,
                Timestamp::now(),
                Some("Revoked from Notebook Permissions blade".to_owned()),
                cancel,
            )?;
            Ok(())
        }));
    }
    if workspace.permissions_sort != sort || (!saving && workspace.permission_change.is_some()) {
        workspace.permissions_sort = sort;
        ui.ctx().request_repaint();
    }
}

fn sort_header(
    ui: &mut Ui,
    sort: &mut NotebookPermissionsSort,
    column: NotebookPermissionsSortColumn,
    label: &str,
) {
    let indicator = NotebookPermissionsRow::sort_indicator(*sort, column);
    if ui
        .add(Button::new(RichText::new(format!("{label}{indicator}")).strong()).frame(false))
        .clicked()
    {
        sort.toggle(column);
    }
}

use crate::app::MyApp;
use crate::background_load::launch;
use crate::background_load::load_with_activity;
use crate::inventory_table::show_inventory_result_count;
use crate::inventory_table::show_inventory_table;
use crate::load_state::LoadState;
use crate::notebook_permissions_cache::NotebookPermissionsCache;
use crate::notebook_permissions_filter::NotebookPermissionsFilter;
use crate::notebook_permissions_row::NotebookPermissionsRow;
use crate::notebook_permissions_sort::NotebookPermissionsSort;
use crate::notebook_permissions_sort_column::NotebookPermissionsSortColumn;
use crate::portal_page::PortalPage;
use crate::portal_search::portal_search;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::rule_profile_picker::show_rule_profile_picker;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Button;
use eframe::egui::Color32;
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

    let (mut human_profile_id, mut sort, mut search, mut write_only, mut filter) = {
        let Some(workspace) = app.notebooks.open.get_mut(&notebook_id) else {
            ui.label("Notebook could not be loaded.");
            return;
        };
        (
            workspace.human_profile_id.clone(),
            workspace.permissions_sort,
            workspace.permissions_search.clone(),
            workspace.permissions_write_only,
            workspace.permissions_filter,
        )
    };

    let Some(policy) = app.agent_chat.ready_rules() else {
        app.agent_chat.show_rules_status(ui);
        return;
    };
    let manage = ui
        .horizontal_wrapped(|ui| {
            let manage = show_rule_profile_picker(ui, policy, &mut human_profile_id);
            ui.separator();
            manage.or_else(|| {
                PortalTabOpen::from_navigation_response(
                    &ui.link("Manage profiles and rules"),
                    || PortalTabTarget::Page(PortalPage::AgentChatTools),
                )
            })
        })
        .inner;
    if let Some(open) = manage {
        open.apply(app);
        return;
    }
    let profile = match policy.profile(&human_profile_id) {
        Ok(profile) => profile,
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
            return;
        }
    };
    if let Some(workspace) = app.notebooks.open.get_mut(&notebook_id)
        && workspace.set_profile(&store, human_profile_id.clone())
    {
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
        ui.add(ShellCheckbox::new(&mut write_only, "Writes only"));
        ui.selectable_value(&mut filter, NotebookPermissionsFilter::All, "All");
        ui.selectable_value(&mut filter, NotebookPermissionsFilter::Granted, "Granted");
        ui.selectable_value(
            &mut filter,
            NotebookPermissionsFilter::SavedGrants,
            "Saved grants",
        )
        .tooltip_above("Show only active permits that you can revoke here");
    });
    ui.weak("Profile rows preview commands without arguments. A run checks the actual arguments, caller and scope.");
    ui.weak("Saved grants apply to a cell or notebook. Revoke them here. A one-call approval expires after use.");
    if let Ok(records) = policy.profile_records(&profile.id) {
        let pending = records
            .iter()
            .filter(|record| record.current.state == AgentRuleState::DisabledAwaitingReview)
            .count();
        if pending > 0 {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Awaiting review ({pending}). Proposed rules are inactive until enabled."),
            );
            if let Some(open) =
                PortalTabOpen::from_navigation_response(&ui.link("Review proposals"), || {
                    PortalTabTarget::RuleProfile {
                        profile: profile.id.clone(),
                        rule: None,
                    }
                })
            {
                open.apply(app);
                return;
            }
        }
    }
    ui.add_space(6.0);

    let now = Timestamp::now();
    let Some(workspace) = app.notebooks.open.get_mut(&notebook_id) else {
        ui.label("Notebook could not be loaded.");
        return;
    };
    workspace.permissions_search.clone_from(&search);
    workspace.permissions_write_only = write_only;
    workspace.permissions_filter = filter;
    let key = Id::new(("notebook-permissions", store.notebook_path(notebook_id)));
    let rules_generation = app.agent_chat.rules_generation;
    let version = key
        .with((
            workspace.permissions_generation,
            rules_generation,
            &human_profile_id,
            &search,
            write_only,
            filter,
            sort,
        ))
        .value();
    let profile_id = profile.id.clone();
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
                    &profile,
                    &profile,
                    &log,
                    rules_generation,
                    Timestamp::now(),
                    &scope,
                    &search,
                    write_only,
                    filter,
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
    let mut manage_profile = None;
    ui.horizontal(|ui| {
        ui.menu_button("Running jobs by permit", |ui| {
            if cache.running.is_empty() {
                ui.weak("No running jobs using grants");
            }
            for permit in &cache.running {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} · {}", permit.operation, permit.scope))
                        .tooltip_above(permit.permit_id.to_string());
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
                        } else if row.granted || row.denied {
                            let link = ui
                                .link("View rules")
                                .tooltip_above("Review or disable rules in this profile");
                            if let Some(open) =
                                PortalTabOpen::from_navigation_response(&link, || {
                                    PortalTabTarget::RuleProfile {
                                        profile: profile_id.clone(),
                                        rule: None,
                                    }
                                })
                            {
                                manage_profile = Some(open);
                            }
                        } else {
                            if ui
                                .add(
                                    Button::new(format!("Grant ({})", row.principal.label()))
                                        .frame_when_inactive(false),
                                )
                                .tooltip_above(format!(
                                    "Grant `{}` with any arguments for {} in this notebook.",
                                    row.command_name,
                                    row.principal.label()
                                ))
                                .clicked()
                            {
                                grant_row_index = Some(row_index);
                            }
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
                            .tooltip_above(&row.source_label);
                    });
                    row_ui.col(|ui| {
                        ui.add(Label::new(RichText::new(&row.display_name).monospace()).truncate())
                            .tooltip_above(&row.description);
                    });
                });
            });
    });

    if let Some(open) = manage_profile {
        open.apply(app);
        return;
    }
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

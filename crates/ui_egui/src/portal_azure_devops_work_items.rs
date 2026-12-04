use crate::app::MyApp;
use crate::azure_devops_project_data::AzureDevOpsProjectData;
use crate::azure_devops_project_inventory::ProjectKey;
use crate::azure_devops_work_item_scope::AzureDevOpsWorkItemScope;
use crate::azure_devops_work_item_table_ui::show_flat_work_items;
use crate::azure_devops_work_item_table_ui::show_tree_work_items;
use crate::azure_devops_work_item_tree::AzureDevOpsWorkItemTree;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectWorkItemListRequest;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::ComboBox;
use eframe::egui::Ui;
use teamy_tracing::gui::DiagnosticReportView;

pub(crate) fn show_azure_devops_work_items(app: &mut MyApp, ui: &mut Ui, key: ProjectKey) {
    let (organization, auth, project) = &key;
    select_inventory_scope(app, ui, &key);
    let scope = app
        .azure
        .azure_devops_projects
        .work_item_scope(&key)
        .clone();
    if matches!(scope, AzureDevOpsWorkItemScope::Team(_)) {
        return;
    }
    let scoped_key = (key.clone(), scope.clone());
    let inventory = &app.azure.azure_devops_projects;
    match &scope {
        AzureDevOpsWorkItemScope::Recent => {
            use PortalAzureDevOpsProjectView::WorkItems;
            let state = inventory.section(organization, *auth, *project, WorkItems);
            match state {
                Loadable::NotLoaded => {
                    app.load_azure_devops_project_section(organization, *project, WorkItems, false);
                    return;
                }
                Loadable::Loading { .. } | Loadable::Failed { .. } => {
                    show_loading_state(ui, state, "work items");
                    return;
                }
                Loadable::Loaded { .. } => {}
            }
        }
        AzureDevOpsWorkItemScope::Backlog(..) => match inventory.backlog_rows.get(&scoped_key) {
            None | Some(Loadable::NotLoaded) => {
                app.load_azure_devops_work_item_scope(&key, &scope, false);
                return;
            }
            Some(state @ (Loadable::Loading { .. } | Loadable::Failed { .. })) => {
                show_loading_state(ui, state, "work items");
                return;
            }
            Some(Loadable::Loaded { .. }) => {}
        },
        AzureDevOpsWorkItemScope::Team(_) => return,
    }

    let inventory = &app.azure.azure_devops_projects;
    let rows = match &scope {
        AzureDevOpsWorkItemScope::Recent => {
            let Some(AzureDevOpsProjectData::WorkItems(rows)) = inventory
                .section(
                    organization,
                    *auth,
                    *project,
                    PortalAzureDevOpsProjectView::WorkItems,
                )
                .as_loaded()
            else {
                return;
            };
            rows.as_slice()
        }
        AzureDevOpsWorkItemScope::Backlog(..) => {
            let Some(rows) = inventory
                .backlog_rows
                .get(&scoped_key)
                .and_then(Loadable::as_loaded)
            else {
                return;
            };
            rows.as_slice()
        }
        AzureDevOpsWorkItemScope::Team(_) => return,
    };
    let table_id = ui.make_persistent_id(("devops-work-item-table", &scope));
    let mode_id = ui.make_persistent_id("devops-work-item-tree-mode");
    let mut tree = ui
        .data(|data| data.get_temp::<bool>(mode_id))
        .unwrap_or(false);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut tree, false, "List");
        ui.selectable_value(&mut tree, true, "Hierarchy");
        if matches!(scope, AzureDevOpsWorkItemScope::Recent) {
            ui.weak(format!(
                "Up to {} most recently changed work items",
                AzureDevOpsProjectWorkItemListRequest::DEFAULT_LIMIT,
            ));
        }
    });
    ui.data_mut(|data| data.insert_temp(mode_id, tree));

    let mut load_parents = None;
    let open = if tree {
        let parents = AzureDevOpsWorkItemTree::missing_parents(rows);
        let state = inventory.ancestor_rows.get(&(key.clone(), parents.clone()));
        let ancestors = match state {
            None if !parents.is_empty() => {
                load_parents = Some((parents, false));
                &[]
            }
            Some(Loadable::Loaded { value, .. }) => value.as_slice(),
            Some(state @ (Loadable::Loading { .. } | Loadable::Failed { .. })) => {
                show_loading_state(ui, state, "parent work items");
                if matches!(state, Loadable::Failed { .. })
                    && ui.small_button("Retry parents").clicked()
                {
                    load_parents = Some((parents, true));
                }
                &[]
            }
            _ => &[],
        };
        show_tree_work_items(ui, table_id, rows, ancestors, &mut app.azure.checkboxes)
    } else {
        show_flat_work_items(ui, table_id, rows, &mut app.azure.checkboxes)
    };
    if let Some((parents, refresh)) = load_parents {
        app.load_azure_devops_work_item_ancestors(&key, parents, refresh);
    }
    if let Some(open) = open {
        open.apply(app);
    }
}

fn select_inventory_scope(app: &mut MyApp, ui: &mut Ui, key: &ProjectKey) {
    let (organization, auth, project) = key;
    let inventory = &app.azure.azure_devops_projects;
    let current_scope = inventory.work_item_scope(key);
    use PortalAzureDevOpsProjectView::Teams;
    let team_state = inventory.section(organization, *auth, *project, Teams);
    let teams = match team_state.as_loaded() {
        Some(AzureDevOpsProjectData::Teams(teams)) => teams.as_slice(),
        _ => &[],
    };
    let team_label = match current_scope.team() {
        None => "Recent (project-wide)".to_owned(),
        Some(id) => teams
            .iter()
            .find(|team| team.id == id)
            .map_or_else(|| id.to_string(), |team| team.name.clone()),
    };
    let mut scope = current_scope.clone();
    let mut load_teams = None;
    let mut load_levels = None;
    ui.horizontal_wrapped(|ui| {
        ui.label("Scope");
        ComboBox::from_id_salt("work-item-team")
            .selected_text(team_label)
            .show_ui(ui, |ui| {
                if matches!(team_state, Loadable::NotLoaded) {
                    load_teams = Some(false);
                }
                if ui.selectable_label(matches!(scope, AzureDevOpsWorkItemScope::Recent), "Recent (project-wide)").clicked() {
                    scope = AzureDevOpsWorkItemScope::Recent;
                }
                if teams.is_empty() {
                    show_loading_state(ui, team_state, "teams");
                    if matches!(team_state, Loadable::Failed { .. }) && ui.small_button("Retry").clicked() {
                        load_teams = Some(true);
                    }
                    if matches!(team_state, Loadable::Loaded { .. }) {
                        ui.weak("No teams");
                    }
                }
                for team in teams {
                    let selected = scope.team() == Some(team.id);
                    if ui.selectable_label(selected, &team.name).clicked() && !selected {
                        scope = AzureDevOpsWorkItemScope::Team(team.id);
                    }
                }
            });
        let Some(team) = scope.team() else {
            return;
        };
        let team_scope = AzureDevOpsWorkItemScope::Team(team);
        let state = inventory.backlog_levels.get(&(key.clone(), team_scope.clone()));
        let Some(levels) = state.and_then(Loadable::as_loaded) else {
            if let Some(state) = state {
                show_loading_state(ui, state, "backlog levels");
                if matches!(state, Loadable::Failed { .. }) && ui.small_button("Retry").clicked() {
                    load_levels = Some((team_scope, true));
                }
            } else {
                load_levels = Some((team_scope, false));
            }
            return;
        };
        let selected = match &scope {
            AzureDevOpsWorkItemScope::Backlog(_, id) => levels.iter().find(|level| &level.id == id),
            _ => None,
        };
        let mut visible_levels: Vec<_> = levels.iter().filter(|level| !level.is_hidden).collect();
        visible_levels.sort_by_key(|level| std::cmp::Reverse(level.rank));
        ui.label("Backlog");
        ComboBox::from_id_salt("work-item-backlog")
            .selected_text(selected.map_or("Choose backlog", |level| level.name.as_str()))
            .show_ui(ui, |ui| {
                if visible_levels.is_empty() {
                    ui.weak("No enabled backlog levels");
                }
                for level in visible_levels {
                    let current = matches!(&scope, AzureDevOpsWorkItemScope::Backlog(_, id) if id == &level.id);
                    if ui.selectable_label(current, &level.name).clicked() {
                        scope = AzureDevOpsWorkItemScope::Backlog(team, level.id.clone());
                    }
                }
            });
    });
    if scope != *current_scope {
        app.azure
            .azure_devops_projects
            .select_work_item_scope(key.clone(), scope);
        ui.ctx().request_repaint();
    }
    if let Some(refresh) = load_teams {
        app.load_azure_devops_project_section(organization, *project, Teams, refresh);
    }
    if let Some((team_scope, refresh)) = load_levels {
        app.load_azure_devops_work_item_scope(key, &team_scope, refresh);
    }
}

fn show_loading_state<T>(ui: &mut Ui, state: &Loadable<T>, subject: &str) {
    match state {
        Loadable::NotLoaded | Loadable::Loading { .. } => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Loading {subject}…"));
            });
        }
        Loadable::Failed { error, .. } => {
            ui.label(format!("Could not load {subject}."));
            ui.collapsing("Error details", |ui| {
                DiagnosticReportView::new(error).show(ui)
            });
        }
        Loadable::Loaded { .. } => {}
    }
}

use crate::app::MyApp;
use crate::azure_devops_pipeline_data::AzureDevOpsPipelineData;
use crate::azure_devops_pipeline_run_row::AzureDevOpsPipelineRunRow;
use crate::azure_devops_pipeline_security_row::AzureDevOpsPipelineSecurityRow;
use crate::azure_devops_pipeline_variables_ui::show_azure_devops_pipeline_variables;
use crate::entra_directory_ui::loaded;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::resource_detail_header::resource_detail_header;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_expansion_toggle::sidebar_expansion_toggle;
use crate::sidebar_expansion_toggle::sidebar_vertical_collapse_toggle;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinition;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionSecurityReport;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildListLimit;
use cloud_terrastodon_azure_devops::AzureDevOpsGitBranchName;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::Margin;
use eframe::egui::Panel;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use std::borrow::Cow;
use std::collections::HashMap;

pub(crate) fn show_azure_devops_pipeline(
    app: &mut MyApp,
    ui: &mut Ui,
    organization: &AzureDevOpsOrganizationUrl,
    project: AzureDevOpsProjectId,
    definition_id: AzureDevOpsBuildDefinitionId,
    view: &PortalAzureDevOpsPipelineView,
) {
    let name = app.azure_devops_pipeline_name_in(&app.azure, organization, project, definition_id);
    let needs_definition = name.is_none()
        || matches!(
            view,
            PortalAzureDevOpsPipelineView::Settings
                | PortalAzureDevOpsPipelineView::Yaml(_)
                | PortalAzureDevOpsPipelineView::Variables
        );
    let title = name.map_or_else(
        || Cow::Owned(format!("Pipeline {definition_id}")),
        Cow::Borrowed,
    );
    if resource_detail_header(
        ui,
        &title,
        "Pipeline",
        "Pipelines",
        PortalAzureDevOpsProjectView::Pipelines.icon(),
        &PortalAzureDevOpsProjectView::Pipelines.target(organization, project),
    )
    .is_some_and(|open| open.apply(app))
    {
        return;
    }

    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    let open = if sidebar.collapsed_vertically {
        None
    } else {
        let expanded = sidebar.expanded;
        let open = Panel::left(ui.make_persistent_id("devops-pipeline-navigation"))
            .exact_size(if expanded { 174.0 } else { 44.0 })
            .resizable(false)
            .frame(Frame::new().fill(Color32::WHITE))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                sidebar_expansion_toggle(ui, &mut sidebar.expanded, "pipeline navigation");
                sidebar_vertical_collapse_toggle(
                    ui,
                    &mut sidebar.collapsed_vertically,
                    "pipeline navigation",
                );
                ScrollArea::vertical()
                    .show(ui, |ui| {
                        let mut destination = None;
                        for section in PortalAzureDevOpsPipelineView::ALL {
                            let active =
                                std::mem::discriminant(&section) == std::mem::discriminant(view);
                            if let Some(open) = navigation_tile(
                                ui,
                                section.label(),
                                section.icon(),
                                active,
                                expanded,
                                || {
                                    let section = if active { view.clone() } else { section };
                                    section.target(organization, project, definition_id)
                                },
                            ) {
                                destination = Some(open);
                            }
                        }
                        destination
                    })
                    .inner
            })
            .inner;
        app.tabs.set_pane_resource_navigation(pane, sidebar);
        open
    };
    if open.is_some_and(|open| open_pipeline_section(app, ui, open)) {
        return;
    }

    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 8)))
        .show(ui, |ui| {
            app.show_azure_devops_credentials_for(ui, organization);
            let Some(authentication) = app.ready_azure_devops_authentication_for(organization)
            else {
                app.show_azure_devops_authentication_required(ui, organization);
                return;
            };
            if needs_definition {
                app.load_azure_devops_pipeline(
                    organization,
                    project,
                    definition_id,
                    &PortalAzureDevOpsPipelineView::Settings,
                    false,
                );
            }
            ui.push_id(
                (
                    organization,
                    project,
                    definition_id,
                    authentication,
                    app.azure.account_generation,
                ),
                |ui| {
                    show_pipeline_section(
                        app,
                        ui,
                        organization,
                        project,
                        definition_id,
                        authentication,
                        view,
                    );
                },
            );
        });
}

fn show_pipeline_section(
    app: &mut MyApp,
    ui: &mut Ui,
    organization: &AzureDevOpsOrganizationUrl,
    project: AzureDevOpsProjectId,
    definition_id: AzureDevOpsBuildDefinitionId,
    authentication: AzureDevOpsAuthSelection,
    view: &PortalAzureDevOpsPipelineView,
) {
    let inventory = &app.azure.azure_devops_pipelines;
    let definition = inventory
        .definition(organization, authentication, project, definition_id)
        .cloned();
    if let PortalAzureDevOpsPipelineView::Yaml(branch) = view {
        let repo_id = if let Some(AzureDevOpsPipelineData::Yaml(file)) = inventory
            .section(organization, authentication, project, definition_id, view)
            .as_loaded()
        {
            file.repository_id
        } else {
            let Some(definition) = definition.as_ref() else {
                loaded(
                    ui,
                    inventory.section(
                        organization,
                        authentication,
                        project,
                        definition_id,
                        &PortalAzureDevOpsPipelineView::Settings,
                    ),
                    "Could not load the pipeline definition.",
                );
                return;
            };
            let Some(path) = definition.process.yaml_filename.as_ref() else {
                ui.label("This pipeline has no YAML file.");
                return;
            };
            match definition.repository.azure_repos_id() {
                Ok(repo_id) => repo_id,
                Err(error) => {
                    ui.monospace(path.to_string());
                    ui.label(error.to_string());
                    return;
                }
            }
        };
        app.load_azure_devops_pipeline_branches(organization, authentication, repo_id, false);
        let branches =
            app.azure
                .azure_devops_pipelines
                .branches(organization, authentication, repo_id);
        let default_branch = definition
            .as_ref()
            .and_then(|definition| definition.repository.default_branch.as_deref());
        let selected = show_branch_picker(ui, default_branch, branch.as_ref(), branches);
        if selected.as_ref() != branch.as_ref() {
            open_pipeline_section(
                app,
                ui,
                PortalTabOpen::Current(PortalAzureDevOpsPipelineView::Yaml(selected).target(
                    organization,
                    project,
                    definition_id,
                )),
            );
            return;
        }
    }

    app.load_azure_devops_pipeline(organization, project, definition_id, view, false);
    let response = app.azure.azure_devops_pipelines.section(
        organization,
        authentication,
        project,
        definition_id,
        view,
    );
    let failure = match view {
        PortalAzureDevOpsPipelineView::RunHistory => "Could not load the pipeline's runs.",
        PortalAzureDevOpsPipelineView::Security => "Could not load pipeline security.",
        PortalAzureDevOpsPipelineView::Yaml(_) => "Could not load the YAML file from this branch.",
        _ => "Could not load the pipeline definition.",
    };
    let Some(data) = loaded(ui, response, failure) else {
        return;
    };
    match data {
        AzureDevOpsPipelineData::Runs(runs) => {
            if let Some(open) = show_pipeline_runs(ui, runs, &mut app.azure.checkboxes) {
                open.apply(app);
            }
        }
        AzureDevOpsPipelineData::Security(report) => {
            show_pipeline_security(ui, report, &mut app.azure.checkboxes);
        }
        AzureDevOpsPipelineData::Definition(_) => {
            let Some(definition) = definition else {
                return;
            };
            if *view == PortalAzureDevOpsPipelineView::Variables {
                show_azure_devops_pipeline_variables(
                    app,
                    ui,
                    organization,
                    project,
                    authentication,
                    &definition,
                );
            } else if let Some(open) =
                show_pipeline_settings(ui, organization, project, &definition)
            {
                open_pipeline_section(app, ui, open);
            }
        }
        AzureDevOpsPipelineData::Yaml(file) => {
            ui.horizontal(|ui| {
                ui.monospace(file.path.to_string());
                if let Some(branch) = &file.branch {
                    ui.weak(branch.to_string());
                }
                if ui.small_button("Copy YAML").clicked() {
                    ui.ctx().copy_text(file.content.clone());
                }
            });
            ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        Label::new(RichText::new(&file.content).monospace())
                            .wrap_mode(TextWrapMode::Extend)
                            .selectable(true),
                    );
                });
        }
    }
}

fn show_branch_picker(
    ui: &mut Ui,
    default_branch: Option<&str>,
    branch: Option<&AzureDevOpsGitBranchName>,
    branches: &Loadable<Vec<AzureDevOpsGitBranchName>>,
) -> Option<AzureDevOpsGitBranchName> {
    let mut selected = branch.cloned();
    let default_branch =
        default_branch.map(|branch| branch.strip_prefix("refs/heads/").unwrap_or(branch));
    ui.horizontal(|ui| {
        ui.label("Branch");
        ComboBox::from_id_salt("pipeline-yaml-branch")
            .selected_text(branch.map_or_else(
                || default_branch.unwrap_or("Default branch").to_owned(),
                ToString::to_string,
            ))
            .show_ui(ui, |ui| {
                let label = default_branch.map_or_else(
                    || "Default branch".to_owned(),
                    |branch| format!("Default · {branch}"),
                );
                if ui.selectable_value(&mut selected, None, label).clicked() {
                    ui.close();
                }
                if let Some(branches) = loaded(ui, branches, "Could not list repository branches.")
                {
                    for branch in branches {
                        if ui
                            .selectable_value(
                                &mut selected,
                                Some(branch.clone()),
                                branch.to_string(),
                            )
                            .clicked()
                        {
                            ui.close();
                        }
                    }
                }
            });
    });
    selected
}

fn show_pipeline_runs(
    ui: &mut Ui,
    runs: &[AzureDevOpsPipelineRunRow],
    checked_rows: &mut HashMap<Id, bool>,
) -> Option<PortalTabOpen> {
    if runs.is_empty() {
        ui.label("No pipeline runs.");
        return None;
    }
    if runs.len() >= AzureDevOpsBuildListLimit::DEFAULT.get() as usize {
        ui.weak(format!(
            "Latest {} runs",
            AzureDevOpsBuildListLimit::DEFAULT
        ));
    }
    let id = ui.make_persistent_id("pipeline-run-history");
    let columns = [
        ReflectedTableColumn::new("Queued (UTC)", "build.queue_time").with_width(168.0),
        ReflectedTableColumn::new("Build", "build.build_number")
            .with_identifier("build.id")
            .with_link("target"),
        ReflectedTableColumn::new("Branch", "build.source_branch").groupable(),
        ReflectedTableColumn::new("Status", "build.status").groupable(),
        ReflectedTableColumn::new("Result", "build.result").groupable(),
        ReflectedTableColumn::new("Finished (UTC)", "build.finish_time").with_width(168.0),
    ];
    ReflectedTable::new(id, &columns)
        .initially_descending()
        .with_search_hint("Search pipeline runs")
        .with_result_count()
        .show_explorable(ui, runs, |row| id.with(row.build.id), checked_rows)
}

fn show_pipeline_security(
    ui: &mut Ui,
    report: &AzureDevOpsBuildDefinitionSecurityReport,
    checked_rows: &mut HashMap<Id, bool>,
) {
    if let Some(inherits) = report.inherit_permissions {
        ui.label(if inherits {
            "Inheriting project permissions"
        } else {
            "Permission inheritance disabled"
        });
    }
    if report.entries.is_empty() {
        ui.label("No permission entries returned.");
        return;
    }
    let rows: Vec<_> = report
        .entries
        .iter()
        .map(|entry| AzureDevOpsPipelineSecurityRow::new(entry, &report.token))
        .collect();
    let id = ui.make_persistent_id("pipeline-security");
    let columns = [
        ReflectedTableColumn::new("Identity", "name")
            .with_identifier("identity")
            .with_width(220.0),
        ReflectedTableColumn::new("Scope", "scope")
            .with_identifier("scope_token")
            .groupable()
            .with_width(150.0),
        ReflectedTableColumn::new("Allow", "allow"),
        ReflectedTableColumn::new("Deny", "deny"),
    ];
    let _ = ReflectedTable::new(id, &columns)
        .with_search_hint("Search permissions")
        .with_result_count()
        .show_explorable(
            ui,
            &rows,
            |row| id.with((&row.scope_token, &row.identity)),
            checked_rows,
        );
}

fn show_pipeline_settings(
    ui: &mut Ui,
    organization: &AzureDevOpsOrganizationUrl,
    project: AzureDevOpsProjectId,
    definition: &AzureDevOpsBuildDefinition,
) -> Option<PortalTabOpen> {
    Grid::new("pipeline-settings")
        .num_columns(2)
        .spacing([20.0, 6.0])
        .show(ui, |ui| {
            ui.label("Queue status");
            ui.label(definition.queue_status.to_string());
            ui.end_row();
            ui.label("Repository");
            ui.label(
                definition
                    .repository
                    .name
                    .as_deref()
                    .unwrap_or(definition.repository.id.as_str()),
            );
            ui.end_row();
            ui.label("Default branch");
            ui.label(
                definition
                    .repository
                    .default_branch
                    .as_deref()
                    .unwrap_or("—"),
            );
            ui.end_row();
            ui.label("YAML file path");
            let open = if let Some(path) = &definition.process.yaml_filename {
                let response = ui.link(path.to_string());
                PortalTabOpen::from_response(&response, || {
                    PortalAzureDevOpsPipelineView::Yaml(None).target(
                        organization,
                        project,
                        definition.id,
                    )
                })
            } else {
                ui.label("—");
                None
            };
            ui.end_row();
            open
        })
        .inner
}

fn open_pipeline_section(app: &mut MyApp, ui: &Ui, open: PortalTabOpen) -> bool {
    match open {
        PortalTabOpen::Current(target) => {
            app.tabs.replace_current(target);
            app.record_portal_visit();
            app.after_history_navigation();
            ui.ctx().request_repaint();
            true
        }
        open => open.apply(app),
    }
}

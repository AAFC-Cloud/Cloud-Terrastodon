use crate::app::MyApp;
use crate::azure_devops_work_item_description_ui::show_work_item_description;
use crate::azure_devops_work_item_editor::AzureDevOpsWorkItemEditor;
use crate::azure_devops_work_item_form_ui::show_work_item_form;
use crate::azure_devops_work_item_view::AzureDevOpsWorkItemView;
use crate::capture_gui_failure::capture_gui_failure;
use crate::entra_directory_ui::loaded;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_section_tabs::portal_section_tabs;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::resource_detail_header::resource_detail_header;
use crate::resource_output::format_label;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemIdentity;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::CollapsingHeader;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::ImageSource;
use eframe::egui::Margin;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use std::sync::Arc;
use std::time::Instant;
use teamy_tracing::gui::DiagnosticReportView;

pub(crate) fn show_azure_devops_work_item(
    app: &mut MyApp,
    ui: &mut Ui,
    organization: &AzureDevOpsOrganizationUrl,
    project: AzureDevOpsProjectId,
    id: AzureDevOpsWorkItemId,
) {
    let title = app
        .azure_devops_work_item_title_in(&app.azure, organization, project, id)
        .map_or_else(
            || format!("Work item {id}"),
            |title| format!("#{id} {title}"),
        );
    let editor = app
        .ready_azure_devops_authentication_for(organization)
        .and_then(|auth| {
            app.azure
                .azure_devops_work_items
                .get(organization, project, id, auth)
        });
    let work_item_type = editor
        .and_then(|editor| editor.item.as_loaded())
        .and_then(|item| item.fields.work_item_type.as_ref())
        .map_or("Work item", AsRef::as_ref);
    let work_items = PortalAzureDevOpsProjectView::WorkItems;
    let icon = editor
        .and_then(|editor| editor.form.as_loaded())
        .and_then(|form| {
            let svg = form.icon_svg.as_ref()?;
            let name = form.work_item_type.icon.as_deref()?;
            let color = form.work_item_type.color.as_deref().unwrap_or_default();
            Some(ImageSource::Bytes {
                uri: format!("bytes://work-item-icon/{organization}/{name}/{color}.svg").into(),
                bytes: svg.as_bytes().to_vec().into(),
            })
        })
        .unwrap_or_else(|| work_items.icon());
    if resource_detail_header(
        ui,
        &title,
        work_item_type,
        "Work items",
        icon,
        &work_items.target(organization, project),
    )
    .is_some_and(|open| open.apply(app))
    {
        return;
    }

    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 8)))
        .show(ui, |ui| {
            let has_changes = app
                .ready_azure_devops_authentication_for(organization)
                .is_some_and(|auth| {
                    app.azure
                        .azure_devops_work_items
                        .get(organization, project, id, auth)
                        .is_some_and(AzureDevOpsWorkItemEditor::is_dirty)
                });
            let is_saving =
                app.is_saving_azure_devops_work_item_in(&app.azure, organization, project, id);
            ui.add_enabled_ui(!has_changes && !is_saving, |ui| {
                app.show_azure_devops_credentials_for(ui, organization);
            });
            let Some(authentication) = app.ready_azure_devops_authentication_for(organization)
            else {
                app.show_azure_devops_authentication_required(ui, organization);
                return;
            };
            app.load_azure_devops_work_item(organization, project, id, false);
            let view_id = ui.make_persistent_id((organization, project, id, "work-item-view"));
            let demo_mode = app.egui_config.demo_mode;
            let mut view = if demo_mode {
                AzureDevOpsWorkItemView::Rich
            } else {
                ui.data(|data| data.get_temp::<AzureDevOpsWorkItemView>(view_id))
                    .unwrap_or_default()
            };
            if !demo_mode {
                ui.horizontal_wrapped(|ui| {
                    portal_section_tabs(
                        ui,
                        &mut view,
                        AzureDevOpsWorkItemView::ALL,
                        AzureDevOpsWorkItemView::label,
                    );
                });
                ui.data_mut(|data| data.insert_temp(view_id, view));
            }
            if view == AzureDevOpsWorkItemView::Rich && !demo_mode {
                app.load_azure_devops_work_item_form(organization, project, id, false);
            }
            let Some(editor) = app.azure.azure_devops_work_items.get_mut(
                organization,
                project,
                id,
                authentication,
            ) else {
                return;
            };
            let Some(item) = loaded(ui, &editor.item, "Could not load this work item.") else {
                return;
            };
            let Some(draft) = &mut editor.draft else {
                return;
            };

            let has_changes = draft.has_changes(item);
            let validation_error = draft.validation_error(item);
            let (save, open_shell) = ui
                .horizontal_wrapped(|ui| {
                    let clicked = ui
                        .add_enabled(
                            !is_saving && has_changes && validation_error.is_none(),
                            Button::new("Save"),
                        )
                        .clicked();
                    if is_saving {
                        ui.spinner();
                        ui.label("Saving work item…");
                    } else if let Some(error) = validation_error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    } else if has_changes {
                        ui.weak("Unsaved changes");
                    } else if editor.save.as_loaded().is_some() {
                        ui.weak("Saved");
                    }
                    let open_notebook = if demo_mode {
                        None
                    } else {
                        app.notebooks.show_store_variable(
                            ui,
                            view_id.with(("stored-work-item", authentication)),
                            Button::new("Store as variable"),
                            "Store the last saved revision, including custom fields.",
                            Some(|| CliOutput::facet(Arc::clone(item))),
                        )
                    };
                    (clicked, open_notebook)
                })
                .inner;
            ui.separator();
            if let Loadable::Failed { error, .. } = &editor.save {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Could not save this work item. Your changes are still here.",
                );
                CollapsingHeader::new("Save error details")
                    .show(ui, |ui| DiagnosticReportView::new(error).show(ui));
            }
            let mut retry_form = false;
            match view {
                AzureDevOpsWorkItemView::Rich => {
                    ScrollArea::vertical()
                        .id_salt((view_id, "rich"))
                        .show(ui, |ui| {
                            let title_label = ui.label("Title");
                            ui.add_enabled(
                                !is_saving,
                                TextEdit::singleline(&mut draft.title).desired_width(f32::INFINITY),
                            )
                            .labelled_by(title_label.id);
                            ui.add_space(8.0);
                            show_work_item_details(ui, item, demo_mode);
                            ui.separator();
                            let form = editor.form.as_loaded();
                            if !demo_mode && item.fields.work_item_type.is_some() {
                                match &editor.form {
                                    Loadable::NotLoaded | Loadable::Loading { .. } => {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label("Loading process form");
                                        });
                                        return;
                                    }
                                    Loadable::Failed { error, .. } => {
                                        ui.horizontal(|ui| {
                                            ui.label("Process form unavailable");
                                            retry_form = ui.small_button("Retry").clicked();
                                        });
                                        CollapsingHeader::new("Process form error details")
                                            .show(ui, |ui| {
                                                DiagnosticReportView::new(error).show(ui)
                                            });
                                    }
                                    Loadable::Loaded { .. } => {}
                                }
                            }
                            if let Some(form) = form
                                && !demo_mode
                                && form.work_item_type.layout.is_some()
                            {
                                show_work_item_form(ui, form, item, draft, !is_saving);
                            } else {
                                ui.horizontal(|ui| {
                                    let state_label = ui.label("State");
                                    ui.add_enabled(
                                        !is_saving,
                                        TextEdit::singleline(&mut draft.state),
                                    )
                                    .labelled_by(state_label.id);
                                });
                                ui.add_space(8.0);
                                show_work_item_description(
                                    ui,
                                    &mut draft.description,
                                    item.multiline_fields_format
                                        .get("System.Description")
                                        .map(String::as_str),
                                    !is_saving,
                                );
                            }
                        });
                }
                AzureDevOpsWorkItemView::Tree => {
                    ScrollArea::both()
                        .id_salt((view_id, "tree"))
                        .show(ui, |ui| {
                            ReflectedValue::new(item.as_ref()).show(ui);
                        });
                }
                AzureDevOpsWorkItemView::Text => {
                    let format_id = view_id.with("text-format");
                    let mut format = ui
                        .data(|data| data.get_temp(format_id))
                        .unwrap_or(OutputFormat::Json);
                    ui.horizontal_wrapped(|ui| {
                        portal_section_tabs(
                            ui,
                            &mut format,
                            [OutputFormat::Json, OutputFormat::FacetPretty],
                            format_label,
                        );
                    });
                    ui.data_mut(|data| data.insert_temp(format_id, format));
                    app.azure.resource_output.show(
                        ui,
                        format,
                        item,
                        CliOutput::facet,
                        app.executor.cancellation(),
                    );
                }
            }
            if retry_form {
                app.load_azure_devops_work_item_form(organization, project, id, true);
            }
            if save && let Err(error) = app.save_azure_devops_work_item(organization, project, id) {
                let error = capture_gui_failure(error, "Could not prepare the work-item update");
                let now = Instant::now();
                if let Some(editor) = app.azure.azure_devops_work_items.get_mut(
                    organization,
                    project,
                    id,
                    authentication,
                ) {
                    editor.save = Loadable::Failed {
                        error,
                        started_at: now,
                        finished_at: now,
                    };
                }
            }
            if let Some((open, notebook_id, name)) = open_shell {
                app.open_notebook_variable(open, notebook_id, name, ui.ctx());
            }
        });
}

fn show_work_item_details(ui: &mut Ui, item: &AzureDevOpsWorkItem, demo_mode: bool) {
    let assignee = (!demo_mode)
        .then(|| {
            let assignee = item.fields.additional.get("System.AssignedTo")?;
            facet_json::from_str::<AzureDevOpsWorkItemIdentity>(assignee.as_ref())
                .ok()?
                .display_name
        })
        .flatten();
    let fields = [
        ("ID", Some(item.id.to_string())),
        (
            "Type",
            item.fields.work_item_type.as_ref().map(ToString::to_string),
        ),
        ("Assigned to", assignee),
        (
            "Priority",
            item.fields
                .common_priority
                .map(|priority| priority.to_string()),
        ),
        ("Area", item.fields.area_path.clone()),
        ("Iteration", item.fields.iteration_path.clone()),
        (
            "Created",
            item.fields
                .created_date
                .map(|date| date.strftime("%Y-%m-%d %H:%M UTC").to_string()),
        ),
        (
            "Last changed",
            item.fields
                .changed_date
                .map(|date| date.strftime("%Y-%m-%d %H:%M UTC").to_string()),
        ),
        ("Revision", Some(item.rev.to_string())),
    ];
    Grid::new("work-item-details")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for (name, value) in fields {
                if let Some(value) = value {
                    ui.label(name);
                    ui.label(value);
                    ui.end_row();
                }
            }
        });
}

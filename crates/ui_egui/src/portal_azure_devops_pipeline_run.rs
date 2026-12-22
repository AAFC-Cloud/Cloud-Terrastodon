use crate::app::MyApp;
use crate::azure_devops_pipeline_run_inventory::AzureDevOpsPipelineRunInventory;
use crate::azure_devops_pipeline_run_inventory::PipelineRecordSelection;
use crate::azure_devops_pipeline_timeline::AzureDevOpsPipelineTimeline;
use crate::entra_directory_ui::loaded;
use crate::portal_azure_devops_pipeline_run_target::PortalAzureDevOpsPipelineRunTarget;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::resource_detail_header::resource_detail_header;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_azure_devops::AzureDevOpsBuild;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineRecord;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineRecordId;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::Panel;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::collapsing_header::CollapsingState;
use eframe::egui::vec2;
use jiff::Timestamp;
use std::collections::HashSet;

pub(crate) fn show_azure_devops_pipeline_run(
    app: &mut MyApp,
    ui: &mut Ui,
    target: &PortalAzureDevOpsPipelineRunTarget,
) {
    let title = app.pipeline_run_build(&app.azure, target).map_or_else(
        || format!("Run {}", target.build_id),
        |build| format!("Run #{}", build.build_number),
    );
    if resource_detail_header(
        ui,
        &title,
        "Pipeline run",
        "Run history",
        PortalAzureDevOpsPipelineView::RunHistory.icon(),
        &target.pipeline(),
    )
    .is_some_and(|open| open.apply(app))
    {
        return;
    }
    Frame::NONE
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            app.show_azure_devops_credentials_for(ui, &target.organization);
        });
    let Some(auth) = app.ready_azure_devops_authentication_for(&target.organization) else {
        app.show_azure_devops_authentication_required(ui, &target.organization);
        return;
    };
    app.load_pipeline_run(target, false);
    let Some(run) = app.azure.azure_devops_pipelines.run(target, auth) else {
        return;
    };

    Frame::NONE
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            if let Some(build) = loaded(ui, &run.build, "Could not load the run summary.") {
                show_run_summary(ui, build, app.egui_config.demo_mode);
            }
        });
    ui.separator();

    let mut selected = run.selected;
    let mut timelines_to_load = HashSet::new();
    Panel::left(ui.make_persistent_id((target.build_id, "run-outline")))
        .default_size(280.0)
        .min_size(180.0)
        .resizable(true)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(10, 8)))
        .show(ui, |ui| {
            ui.strong("Stages and jobs");
            ui.add_space(6.0);
            ScrollArea::vertical().show(ui, |ui| {
                if let Some(timeline) =
                    loaded(ui, run.timeline(None), "Could not load the run timeline.")
                {
                    if timeline.children(None).len() == 0 {
                        ui.label("The run has no timeline records yet.");
                    }
                    show_timeline_records(
                        ui,
                        run,
                        timeline,
                        None,
                        None,
                        &mut selected,
                        &mut vec![None],
                        &mut timelines_to_load,
                    );
                }
            });
        });

    for id in timelines_to_load {
        app.load_pipeline_timeline(target, Some(id), false);
    }
    app.azure
        .azure_devops_pipelines
        .run_mut(target, auth)
        .selected = selected;
    let current_log = app
        .azure
        .azure_devops_pipelines
        .run(target, auth)
        .and_then(AzureDevOpsPipelineRunInventory::selected_record)
        .and_then(|record| record.log.as_ref().map(|log| log.id));
    if let Some(log) = current_log {
        app.load_pipeline_log(target, log, false);
    }
    let Some(run) = app.azure.azure_devops_pipelines.run(target, auth) else {
        return;
    };
    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 8)))
        .show(ui, |ui| {
            let Some(record) = run.selected_record() else {
                ui.weak("Select a stage, job, or task to inspect it.");
                return;
            };
            show_record_details(ui, record, app.egui_config.demo_mode);
            ui.separator();
            if let Some(log) = &record.log {
                if let Some(view) = loaded(ui, run.log(log.id), "Could not load the log.") {
                    ui.push_id((target.build_id, auth, log.id), |ui| view.show(ui));
                }
            } else {
                ui.weak("This record has no log.");
            }
        });
}

fn show_run_summary(ui: &mut Ui, build: &AzureDevOpsBuild, demo_mode: bool) {
    ui.horizontal_wrapped(|ui| {
        let status = build
            .result
            .as_ref()
            .map_or_else(|| build.status.to_string(), ToString::to_string);
        ui.label(status_text(&status));
        if let Some(name) = &build.definition.name {
            ui.strong(name.as_str());
        }
        ui.label(format!(
            "Queued {}",
            build.queue_time.strftime("%Y-%m-%d %H:%M:%S UTC")
        ));
        if let Some(elapsed) = duration(build.start_time, build.finish_time) {
            ui.label(elapsed);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.weak("Branch");
        ui.monospace(
            build
                .source_branch
                .strip_prefix("refs/heads/")
                .unwrap_or(&build.source_branch),
        );
        if !build.source_version.is_empty() {
            ui.weak("Commit");
            ui.monospace(&build.source_version);
        }
        if !demo_mode
            && let Some(name) = build
                .requested_for
                .as_ref()
                .and_then(|identity| identity.display_name.as_ref())
        {
            ui.weak("Requested for");
            ui.label(name.to_string());
        }
    });
}

#[allow(
    clippy::too_many_arguments,
    reason = "Pass the causing record, selection, and requested sub-timelines explicitly"
)]
fn show_timeline_records(
    ui: &mut Ui,
    run: &AzureDevOpsPipelineRunInventory,
    timeline: &AzureDevOpsPipelineTimeline,
    timeline_id: Option<AzureDevOpsBuildTimelineId>,
    parent: Option<AzureDevOpsBuildTimelineRecordId>,
    selected: &mut Option<PipelineRecordSelection>,
    timeline_path: &mut Vec<Option<AzureDevOpsBuildTimelineId>>,
    timelines_to_load: &mut HashSet<AzureDevOpsBuildTimelineId>,
) {
    for record in timeline.children(parent) {
        let key = (timeline_id, record.id);
        let status = record_status(record);
        let label = |ui: &mut Ui, selected: &mut Option<PipelineRecordSelection>| {
            if ui
                .selectable_label(*selected == Some(key), &record.name)
                .tooltip_above(format!("{} · {status}", record.r#type))
                .clicked()
            {
                *selected = Some(key);
            }
            if let Some(elapsed) = duration(record.start_time, record.finish_time) {
                ui.weak(elapsed);
            }
        };
        let detail = record
            .details
            .as_ref()
            .map(|details| details.id)
            .filter(|id| !timeline_path.contains(&Some(*id)));
        if timeline.children(Some(record.id)).len() != 0 || detail.is_some() {
            CollapsingState::load_with_default_open(
                ui.ctx(),
                ui.make_persistent_id(key),
                ["Stage", "Phase", "Job"]
                    .iter()
                    .any(|kind| record.r#type.eq_ignore_ascii_case(kind)),
            )
            .show_header(ui, |ui| {
                status_dot(ui, &status);
                label(ui, selected)
            })
            .body(|ui| {
                show_timeline_records(
                    ui,
                    run,
                    timeline,
                    timeline_id,
                    Some(record.id),
                    selected,
                    timeline_path,
                    timelines_to_load,
                );
                if let Some(id) = detail {
                    let response = run.timeline(Some(id));
                    if let Some(detail) =
                        loaded(ui, response, "Could not load the nested timeline.")
                    {
                        timeline_path.push(Some(id));
                        show_timeline_records(
                            ui,
                            run,
                            detail,
                            Some(id),
                            None,
                            selected,
                            timeline_path,
                            timelines_to_load,
                        );
                        timeline_path.pop();
                    } else {
                        timelines_to_load.insert(id);
                    }
                }
            });
        } else {
            ui.horizontal(|ui| {
                status_dot(ui, &status);
                label(ui, selected);
            });
        }
    }
}

fn show_record_details(ui: &mut Ui, record: &AzureDevOpsBuildTimelineRecord, demo_mode: bool) {
    ui.heading(&record.name);
    ui.horizontal_wrapped(|ui| {
        ui.weak(&record.r#type);
        ui.label(status_text(&record_status(record)));
        if let Some(started) = record.start_time {
            ui.label(format!(
                "Started {}",
                started.strftime("%Y-%m-%d %H:%M:%S UTC")
            ));
        }
        if let Some(elapsed) = duration(record.start_time, record.finish_time) {
            ui.label(elapsed);
        }
        if let Some(attempt) = record.attempt.filter(|&attempt| attempt > 1) {
            ui.label(format!("Attempt {attempt}"));
        }
        if !demo_mode && let Some(worker) = &record.worker_name {
            ui.label(format!("Agent {worker}"));
        }
    });
    if let Some(operation) = record
        .current_operation
        .as_deref()
        .filter(|text| !text.is_empty())
    {
        ui.label(operation);
    }
    if let Some(issues) = record.issues.as_ref().filter(|issues| !issues.is_empty()) {
        ui.collapsing(format!("Issues ({})", issues.len()), |ui| {
            ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                for issue in issues {
                    ui.label(format!("{} · {}", issue.r#type, issue.message));
                }
            });
        });
    }
}

fn record_status(record: &AzureDevOpsBuildTimelineRecord) -> String {
    record
        .result
        .as_ref()
        .map_or_else(|| record.state.to_string(), ToString::to_string)
}

fn status_color(status: &str) -> Color32 {
    match status {
        "succeeded" => Color32::from_rgb(35, 134, 76),
        "partiallySucceeded" | "succeededWithIssues" => Color32::from_rgb(156, 100, 24),
        "failed" | "abandoned" => Color32::from_rgb(187, 56, 63),
        "inProgress" => Color32::from_rgb(0, 108, 185),
        _ => Color32::from_gray(117),
    }
}

fn status_dot(ui: &mut Ui, status: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 3.5, status_color(status));
    response.tooltip_above(status);
}

fn status_text(status: &str) -> RichText {
    let label = match status {
        "partiallySucceeded" | "succeededWithIssues" => "Succeeded with issues",
        "inProgress" => "In progress",
        "notStarted" => "Not started",
        "succeeded" => "Succeeded",
        "failed" => "Failed",
        "pending" => "Pending",
        "completed" => "Completed",
        "skipped" => "Skipped",
        "canceled" => "Canceled",
        "abandoned" => "Abandoned",
        label => label,
    };
    RichText::new(label).strong().color(status_color(status))
}

fn duration(start: Option<Timestamp>, finish: Option<Timestamp>) -> Option<String> {
    let seconds = finish?.duration_since(start?).as_secs();
    if seconds < 0 {
        return None;
    }
    Some(match seconds {
        0 => "<1s".to_owned(),
        1..60 => format!("{seconds}s"),
        60..3_600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3_600, (seconds / 60) % 60),
    })
}

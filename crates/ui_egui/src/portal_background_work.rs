mod portal_background_work_logs;

use crate::app::MyApp;
use crate::inventory_table::show_inventory_table;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_command::app_work::ActiveAppWork;
use cloud_terrastodon_command::app_work::AppWorkId;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Panel;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Ui;
use egui_extras::Column;
pub(crate) use portal_background_work_logs::PortalBackgroundWorkLogs;
use std::time::Duration;
use std::time::Instant;
use teamy_tracing::gui::escape_display;
use tracing::error;

/// Format an elapsed duration rounded to whole seconds using `humantime`
/// (e.g., `0s`, `12s`, `1m 5s`, `1h 2m 3s`).
pub(crate) fn format_elapsed_duration(elapsed: Duration) -> String {
    humantime::format_duration(Duration::from_secs(elapsed.as_secs())).to_string()
}

impl MyApp {
    pub(crate) fn select_background_work_logs(&mut self, work_id: AppWorkId, description: String) {
        if let Some(logs) = &mut self.background_work_logs
            && logs.work_id() == work_id
        {
            logs.poll(&self.log_capture);
            return;
        }
        let mut logs = PortalBackgroundWorkLogs::new(work_id, description);
        logs.poll(&self.log_capture);
        self.background_work_logs = Some(logs);
    }

    pub(crate) fn show_background_work(&mut self, ui: &mut Ui) {
        if let Some(logs) = &mut self.background_work_logs {
            logs.poll(&self.log_capture);
        }

        let pending = self.pending_principal_lookups();
        if pending != 0 {
            ui.label(format!("IAM principal lookups pending · {pending}"));
        }

        let work = match self.work_tracker.active_work() {
            Ok(work) => work,
            Err(error) => {
                ui.weak(format!("Background activity unavailable · {error}"));
                self.show_selected_background_work_logs(ui, &[]);
                return;
            }
        };

        if work.is_empty() {
            ui.weak("No work in flight.");
            self.show_selected_background_work_logs(ui, &work);
            return;
        }

        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let demo_mode = self.egui_config.demo_mode;
        let selected_work_id = self
            .background_work_logs
            .as_ref()
            .map(PortalBackgroundWorkLogs::work_id);
        let table = |ui: &mut Ui| {
            show_active_work_table(
                ui,
                work.clone(),
                demo_mode,
                selected_work_id,
                Instant::now(),
            )
        };
        let (clicked_job, cancel_job) = if selected_work_id.is_some() {
            show_work_panel(ui, work.len(), table)
        } else {
            table(ui)
        };

        if let Some((work_id, description)) = cancel_job {
            match self
                .work_tracker
                .cancel(work_id, "Cancelled from background work page")
            {
                Ok(_) => {
                    self.select_background_work_logs(work_id, description);
                    ui.ctx().request_repaint();
                }
                Err(err) => {
                    error!(%err, %work_id, "Could not cancel background work");
                }
            }
        } else if let Some((work_id, description)) = clicked_job {
            self.select_background_work_logs(work_id, description);
            ui.ctx().request_repaint();
        }

        if selected_work_id.is_some() {
            self.show_selected_background_work_logs(ui, &work);
        }
    }

    fn show_selected_background_work_logs(&mut self, ui: &mut Ui, active_work: &[ActiveAppWork]) {
        let Some(logs) = &mut self.background_work_logs else {
            return;
        };
        let demo_mode = self.egui_config.demo_mode;
        let active_match = active_work.iter().find(|job| job.work_id == logs.work_id());
        let status = match active_match {
            Some(job) if job.cancel_requested => "Cancelling…",
            Some(_) => "Running",
            None => "Finished",
        };
        let mut close_logs = false;
        let mut cancel_selected = false;

        if active_work.is_empty() {
            ui.separator();
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let title = if demo_mode {
                "Background work".to_owned()
            } else {
                escape_display(logs.description())
            };
            ui.strong(title);
            ui.weak(format!("· {status}"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(Button::new("Close").frame_when_inactive(false))
                    .clicked()
                {
                    close_logs = true;
                }
                if let Some(job) = active_match
                    && ui
                        .add_enabled(
                            !job.cancel_requested,
                            Button::new(if job.cancel_requested {
                                "Cancelling…"
                            } else {
                                "Cancel"
                            }),
                        )
                        .clicked()
                {
                    cancel_selected = true;
                }
                if ui
                    .add(Button::new("Copy work ID").frame_when_inactive(false))
                    .tooltip_above(logs.work_id_text())
                    .clicked()
                {
                    ui.ctx().copy_text(logs.work_id_text().to_owned());
                }
            });
        });

        if logs.has_records() {
            logs.show_view(ui);
        } else {
            ui.weak("No log entries recorded for this work item yet.");
        }

        if cancel_selected {
            let work_id = logs.work_id();
            if let Err(err) = self
                .work_tracker
                .cancel(work_id, "Cancelled from background work page")
            {
                error!(%err, %work_id, "Could not cancel selected background work");
            }
            ui.ctx().request_repaint();
        }
        if close_logs {
            self.background_work_logs = None;
            ui.ctx().request_repaint();
        }
    }
}

const HEADER_HEIGHT: f32 = 24.0;
const ROW_HEIGHT: f32 = 26.0;

fn show_work_panel<R>(ui: &mut Ui, rows: usize, table: impl FnOnce(&mut Ui) -> R) -> R {
    let height = ui.available_height().max(0.0);
    let row = ROW_HEIGHT + ui.spacing().item_spacing.y;
    // Leave room for the title, filters, count, header and at least one log row.
    let min = (HEADER_HEIGHT + row).min(height);
    let max = (height - 6.0 * row).max(min);
    let initial = (HEADER_HEIGHT + rows as f32 * row).min(height * 0.42);
    Panel::top(ui.make_persistent_id("background-work-table"))
        .frame(Frame::NONE)
        .resizable(true)
        .show_separator_line(true)
        .default_size(initial.clamp(min, max))
        .size_range(min..=max)
        .show(ui, table)
        .inner
}

type SelectedWorkJob = (AppWorkId, String);

fn show_active_work_table(
    ui: &mut Ui,
    mut work: Vec<ActiveAppWork>,
    demo_mode: bool,
    selected_work_id: Option<AppWorkId>,
    now: Instant,
) -> (Option<SelectedWorkJob>, Option<SelectedWorkJob>) {
    let sort_id = ui.make_persistent_id(("active-work", "sort"));
    let mut sort = ui
        .data(|data| data.get_temp::<ReflectedTableSort>(sort_id))
        .unwrap_or(ReflectedTableSort::UNSORTED);
    let display_description = |job: &ActiveAppWork| {
        if demo_mode {
            "Background work".to_owned()
        } else {
            escape_display(&job.description)
        }
    };
    let elapsed_text =
        |started_at| format_elapsed_duration(now.saturating_duration_since(started_at));
    match sort.column {
        0 => work.sort_by_cached_key(|job| sort.text_key(&display_description(job))),
        1 if sort.from_right => {
            work.sort_by_cached_key(|job| sort.text_key(&elapsed_text(job.started_at)));
        }
        1 => work.sort_by_key(|job| now.saturating_duration_since(job.started_at)),
        _ => {}
    }
    if sort.descending {
        work.reverse();
    }

    let height = (ui.available_height() - HEADER_HEIGHT - ui.spacing().item_spacing.y).max(0.0);
    let mut clicked_job = None;
    let mut cancel_job = None;
    show_inventory_table(ui, |table| {
        table
            .id_salt("active-work")
            .min_scrolled_height(height)
            .max_scroll_height(height)
            .sense(Sense::click())
            .column(Column::remainder().clip(true))
            .column(Column::initial(96.0).at_least(80.0).clip(true))
            .column(Column::initial(96.0).at_least(86.0))
            .header(HEADER_HEIGHT, |mut header| {
                header.col(|ui| sort.show_column_header(ui, "Operation", 0, sort_id));
                header.col(|ui| sort.show_column_header(ui, "Elapsed", 1, sort_id));
                header.col(|ui| {
                    ui.strong("Action");
                });
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, work.len(), |mut row| {
                    let job = &work[row.index()];
                    row.set_selected(selected_work_id == Some(job.work_id));
                    row.col(|ui| {
                        let description = display_description(job);
                        let hover = format!("{description}\nClick row to view correlated logs");
                        let response = ui
                            .add(
                                Label::new(&description)
                                    .truncate()
                                    .selectable(false)
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .tooltip_above(hover);
                        if response.clicked() {
                            clicked_job = Some((job.work_id, job.description.clone()));
                        }
                    });
                    row.col(|ui| {
                        let response = ui
                            .add(
                                Label::new(RichText::new(elapsed_text(job.started_at)).monospace())
                                    .truncate()
                                    .selectable(false)
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if response.clicked() {
                            clicked_job = Some((job.work_id, job.description.clone()));
                        }
                    });
                    row.col(|ui| {
                        let label = if job.cancel_requested {
                            "Cancelling…"
                        } else {
                            "Cancel"
                        };
                        if ui
                            .add_enabled(!job.cancel_requested, Button::new(label))
                            .clicked()
                        {
                            cancel_job = Some((job.work_id, job.description.clone()));
                        }
                    });
                    if row.response().clicked() {
                        clicked_job = Some((job.work_id, job.description.clone()));
                    }
                });
            });
    });
    (clicked_job, cancel_job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    #[test]
    fn format_elapsed_duration_uses_humantime_whole_seconds() {
        assert_eq!(format_elapsed_duration(Duration::from_millis(900)), "0s");
        assert_eq!(format_elapsed_duration(Duration::from_secs(12)), "12s");
        assert_eq!(format_elapsed_duration(Duration::from_secs(65)), "1m 5s");
        assert_eq!(
            format_elapsed_duration(Duration::from_secs(3_665)),
            "1h 1m 5s"
        );
    }

    #[test]
    fn dragging_work_divider_reallocates_height_to_logs() {
        let context = Context::default();
        let draw = |events| {
            let mut split = (0.0, 0.0);
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    show_work_panel(ui, 20, |ui| {
                        ui.set_min_height(ui.available_height());
                    });
                    split = (ui.cursor().top(), ui.available_height());
                },
            );
            output.textures_delta.clear();
            split
        };
        draw(vec![]);
        let (y, logs) = draw(vec![]);
        let start = Pos2::new(300., y);
        let end = Pos2::new(300., y - 120.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        draw(vec![Event::PointerMoved(start), button(start, true)]);
        draw(vec![Event::PointerMoved(end)]);
        draw(vec![button(end, false)]);
        let (after, expanded) = draw(vec![]);
        assert!(expanded > logs + 100., "{logs} -> {expanded}");
        assert!((after + expanded - y - logs).abs() < 1.);
    }

    #[tokio::test]
    async fn active_work_table_supports_row_selection_and_cancel_action() -> eyre::Result<()> {
        let task = tokio::spawn(async {});
        let work_id = AppWorkId::new();
        let now = Instant::now();
        let jobs = vec![ActiveAppWork {
            id: task.id(),
            work_id,
            description: "Load Azure DevOps projects for demo".to_owned(),
            started_at: now - Duration::from_secs(75),
            cancel_requested: false,
        }];
        task.await?;

        let context = Context::default();
        let draw = |events: Vec<Event>| {
            let mut result = (None, None);
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    result = show_active_work_table(ui, jobs.clone(), false, None, now);
                },
            );
            output.textures_delta.clear();
            (result, output.shapes)
        };

        draw(Vec::new());
        let (_, shapes) = draw(Vec::new());
        let find_text = |needle: &str| {
            shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == needle => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
        };
        assert!(find_text("1m 15s").is_some());
        let row_pos = find_text("Load Azure DevOps projects for demo").unwrap();
        let cancel_pos = find_text("Cancel").unwrap();

        let click = |pos| {
            draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ]);
            draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ])
            .0
        };

        let (clicked, cancelled) = click(row_pos);
        assert_eq!(
            clicked,
            Some((work_id, "Load Azure DevOps projects for demo".to_owned()))
        );
        assert!(cancelled.is_none());

        let (_, cancelled) = click(cancel_pos);
        assert_eq!(
            cancelled,
            Some((work_id, "Load Azure DevOps projects for demo".to_owned()))
        );
        Ok(())
    }
}

use crate::app::MyApp;
use crate::inventory_table::show_inventory_table;
use crate::reflected_table_sort::ReflectedTableSort;
use eframe::egui::Label;
use eframe::egui::Ui;
use egui_extras::Column;
use std::time::Instant;
use teamy_tracing::gui::escape_display;

impl MyApp {
    pub(crate) fn show_background_work(&self, ui: &mut Ui) {
        let pending = self.pending_principal_lookups();
        if pending != 0 {
            ui.label(format!("IAM principal lookups pending · {pending}"));
        }

        let mut work = match self.work_tracker.active_work() {
            Ok(work) if work.is_empty() => {
                ui.weak("No work in flight.");
                return;
            }
            Ok(work) => work,
            Err(error) => {
                ui.weak(format!("Background activity unavailable · {error}"));
                return;
            }
        };
        let sort_id = ui.make_persistent_id(("active-work", "sort"));
        let mut sort = ui
            .data(|data| data.get_temp::<ReflectedTableSort>(sort_id))
            .unwrap_or(ReflectedTableSort::UNSORTED);
        let now = Instant::now();
        let elapsed_text = |started_at| {
            format!(
                "{:.1} s",
                now.saturating_duration_since(started_at).as_secs_f64()
            )
        };
        match sort.column {
            0 => work.sort_by_cached_key(|job| sort.text_key(&escape_display(&job.description))),
            1 if sort.from_right => {
                work.sort_by_cached_key(|job| sort.text_key(&elapsed_text(job.started_at)));
            }
            1 => work.sort_by_key(|job| now.saturating_duration_since(job.started_at)),
            _ => {}
        }
        if sort.descending {
            work.reverse();
        }
        const HEADER_HEIGHT: f32 = 24.0;
        let height = (ui.available_height() - HEADER_HEIGHT - ui.spacing().item_spacing.y).max(0.0);
        show_inventory_table(ui, |table| {
            table
                .id_salt("active-work")
                .max_scroll_height(height)
                .column(Column::remainder().clip(true))
                .column(Column::initial(90.0).at_least(75.0).clip(true))
                .header(HEADER_HEIGHT, |mut header| {
                    header.col(|ui| sort.show_column_header(ui, "Operation", 0, sort_id));
                    header.col(|ui| sort.show_column_header(ui, "Elapsed", 1, sort_id));
                })
                .body(|body| {
                    body.rows(26.0, work.len(), |mut row| {
                        let job = &work[row.index()];
                        row.col(|ui| {
                            let description = escape_display(&job.description);
                            ui.add(Label::new(&description).truncate())
                                .on_hover_text(description);
                        });
                        row.col(|ui| {
                            ui.label(elapsed_text(job.started_at));
                        });
                    });
                });
        });
    }
}

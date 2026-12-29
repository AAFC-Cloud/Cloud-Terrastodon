use crate::inventory_table::show_inventory_table;
use crate::portal_log_ui::level_text;
use crate::portal_log_ui::log_record_text;
use crate::portal_log_ui::log_scopes;
use crate::portal_log_ui::log_time_text;
use crate::portal_log_ui::show_record;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Frame;
use eframe::egui::Panel;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use egui_extras::Column;
use std::collections::VecDeque;
use teamy_tracing::capture::LogLevel;
use teamy_tracing::capture::LogRecord;
use teamy_tracing::gui::LogView;
use teamy_tracing::gui::escape_display;

/// A per-run log window. Sequence numbers survive eviction and filtering.
/// Layout only visits the visible rows. Full reports are rendered on demand.
pub(crate) struct RunLogView {
    records: VecDeque<LogRecord>,
    first: usize,
    visible: VecDeque<usize>,
    selected: Option<usize>,
    sort: ReflectedTableSort,
    dirty: bool,
    filters: LogView,
    #[cfg(test)]
    pub(crate) drawn: usize,
}

impl Default for RunLogView {
    fn default() -> Self {
        Self {
            records: VecDeque::new(),
            first: 0,
            visible: VecDeque::new(),
            selected: None,
            sort: ReflectedTableSort::INITIAL,
            dirty: false,
            filters: LogView {
                minimum_level: LogLevel::Info,
                ..Default::default()
            },
            #[cfg(test)]
            drawn: 0,
        }
    }
}

impl RunLogView {
    const CAPACITY: usize = 2048;

    pub(crate) fn push(&mut self, record: LogRecord) {
        if self.records.len() == Self::CAPACITY {
            if self.visible.front() == Some(&self.first) {
                self.visible.pop_front();
            } else if let Some(pos) = self.visible.iter().position(|&id| id == self.first) {
                self.visible.remove(pos);
            }
            if self.selected == Some(self.first) {
                self.selected = None;
            }
            self.records.pop_front();
            self.first += 1;
        }
        if self.filters.matches(&record) {
            self.dirty |= self.sort != ReflectedTableSort::INITIAL
                || self
                    .visible
                    .back()
                    .is_some_and(|id| self.records[*id - self.first].timestamp > record.timestamp);
            self.visible.push_back(self.first + self.records.len());
        }
        self.records.push_back(record);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn retained(&self) -> &VecDeque<LogRecord> {
        &self.records
    }

    fn reindex(&mut self) {
        self.dirty = true;
        self.visible.clear();
        self.visible.extend(
            self.records
                .iter()
                .enumerate()
                .filter_map(|(i, record)| self.filters.matches(record).then_some(self.first + i)),
        );
        if self.selected.is_some_and(|id| !self.visible.contains(&id)) {
            self.selected = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn trace(&mut self) {
        self.filters.minimum_level = LogLevel::Trace;
        self.reindex();
    }

    fn sort_rows(&mut self) {
        if !self.dirty {
            return;
        }
        let sort = self.sort;
        let record = |id: usize| &self.records[id - self.first];
        let rows = self.visible.make_contiguous();
        match sort.column {
            0 if !sort.from_right => rows.sort_by_key(|&id| (record(id).timestamp, id)),
            1 if !sort.from_right => rows.sort_by_key(|&id| (record(id).level as u8, id)),
            _ => rows.sort_by_cached_key(|&id| {
                let entry = record(id);
                let key = match sort.column {
                    0 => sort.text_key(&log_time_text(entry)),
                    1 => sort.text_key(level_text(entry.level)),
                    2 => sort.text_key(&log_scopes(entry)),
                    _ => sort.text_key(&entry.message),
                };
                (key, id)
            }),
        }
        if sort.descending {
            rows.reverse();
        }
        self.dirty = false;
    }

    fn filtered_text(&self) -> String {
        self.visible
            .iter()
            .map(|id| log_record_text(&self.records[*id - self.first]))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        self.show_rows(ui, Some(164.0));
        if let Some(id) = self.selected {
            ui.separator();
            self.show_detail(ui, id, 180.0);
        }
    }

    pub(crate) fn show_full_height(&mut self, ui: &mut Ui) {
        self.show_rows(ui, None);
    }

    fn show_detail(&self, ui: &mut Ui, id: usize, height: f32) {
        ScrollArea::vertical()
            .id_salt(("log-detail", id))
            .max_height(height)
            .min_scrolled_height(height.min(60.0))
            .show(ui, |ui| {
                show_record(ui, &self.records[id - self.first]);
            });
    }

    fn show_rows(&mut self, ui: &mut Ui, fixed_height: Option<f32>) {
        let mut changed = false;
        let following = self.filters.follow_tail;
        ui.horizontal_wrapped(|ui| {
            ui.label("Filter");
            changed |= ui.text_edit_singleline(&mut self.filters.filter).changed();
            ComboBox::from_id_salt("minimum_log_level")
                .selected_text(level_text(self.filters.minimum_level))
                .show_ui(ui, |ui| {
                    for level in [
                        LogLevel::Trace,
                        LogLevel::Debug,
                        LogLevel::Info,
                        LogLevel::Warn,
                        LogLevel::Error,
                    ] {
                        changed |= ui
                            .selectable_value(
                                &mut self.filters.minimum_level,
                                level,
                                level_text(level),
                            )
                            .changed();
                    }
                });
            ui.add(ShellCheckbox::new(
                &mut self.filters.follow_tail,
                "Follow latest",
            ));
        });
        if changed {
            self.reindex();
        }
        let jump = !following && self.filters.follow_tail;
        if jump {
            self.sort = ReflectedTableSort::INITIAL;
            self.dirty = true;
        }
        self.sort_rows();
        let mut count = format!(
            "{} shown · {} retained",
            self.visible.len(),
            self.records.len()
        );
        if self.first > 0 {
            count.push_str(&format!(" · {} earlier records evicted", self.first));
        }
        ui.horizontal_wrapped(|ui| {
            ui.weak(count);
            if ui
                .add_enabled(!self.visible.is_empty(), Button::new("Copy filtered"))
                .tooltip_above("Copy every matching log, including details and offscreen rows")
                .clicked()
            {
                ui.ctx().copy_text(self.filtered_text());
            }
        });
        let sort_id = ui.make_persistent_id("run-log-sort");
        let previous = self.sort;
        const ROW_HEIGHT: f32 = 22.0;
        const HEADER_HEIGHT: f32 = 24.0;
        let spacing = ui.spacing().item_spacing.y;
        let body_height = fixed_height.unwrap_or_else(|| {
            if let Some(id) = self.selected {
                let height = (ui.available_height() * 0.38).clamp(0.0, 220.0);
                Panel::bottom(ui.make_persistent_id("run-log-details"))
                    .exact_size(height)
                    .frame(Frame::NONE)
                    .show(ui, |ui| self.show_detail(ui, id, height));
            }
            (ui.available_height() - HEADER_HEIGHT - spacing).max(0.0)
        });
        let tail = self
            .visible
            .back()
            .copied()
            .filter(|_| self.filters.follow_tail);
        let jump = ui.data_mut(|data| {
            let key = sort_id.with("tail");
            let previous = data.remove_temp::<(usize, usize, f32)>(key);
            let Some(id) = tail else { return false };
            let current = (id, self.visible.len(), body_height);
            data.insert_temp(key, current);
            previous != Some(current)
        });
        #[cfg(test)]
        {
            self.drawn = 0;
        }
        show_inventory_table(ui, |table| {
            let mut table = table
                .id_salt("log-rows")
                .stick_to_bottom(self.filters.follow_tail)
                .min_scrolled_height(body_height)
                .max_scroll_height(body_height)
                .column(Column::initial(56.0).at_least(44.0).clip(true))
                .column(Column::initial(98.0).at_least(65.0).clip(true))
                .column(Column::initial(60.0).at_least(48.0).clip(true))
                .column(Column::initial(146.0).at_least(60.0).clip(true))
                .column(Column::remainder().at_least(50.0).clip(true));
            if jump {
                // Set the viewport before virtualized rows are selected. A scroll-to-row
                // animation would keep chasing the tail during high-volume logging.
                let content = (ROW_HEIGHT + spacing) * self.visible.len() as f32 - spacing;
                table = table.vertical_scroll_offset((content - body_height).max(0.0));
            }
            table
                .header(HEADER_HEIGHT, |mut header| {
                    header.col(|_| {});
                    for (column, label) in ["Time", "Level", "Scopes", "Message"]
                        .into_iter()
                        .enumerate()
                    {
                        header.col(|ui| self.sort.show_column_header(ui, label, column, sort_id));
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, self.visible.len(), |mut row| {
                        #[cfg(test)]
                        {
                            self.drawn += 1;
                        }
                        let id = self.visible[row.index()];
                        let record = &self.records[id - self.first];
                        let active = self.selected == Some(id);
                        row.set_selected(active);
                        row.col(|ui| {
                            if ui
                                .small_button("Copy")
                                .tooltip_above("Copy this log with details")
                                .clicked()
                            {
                                ui.ctx().copy_text(log_record_text(record));
                            }
                        });
                        row.col(|ui| {
                            ui.add(eframe::egui::Label::new(log_time_text(record)).truncate());
                        });
                        row.col(|ui| {
                            let color = match record.level {
                                LogLevel::Trace | LogLevel::Debug => ui.visuals().weak_text_color(),
                                LogLevel::Info => ui.visuals().text_color(),
                                LogLevel::Warn => ui.visuals().warn_fg_color,
                                LogLevel::Error => ui.visuals().error_fg_color,
                            };
                            ui.label(RichText::new(level_text(record.level)).color(color));
                        });
                        row.col(|ui| {
                            let scopes = log_scopes(record);
                            ui.add(eframe::egui::Label::new(&scopes).truncate())
                                .tooltip_above(format!(
                                    "{scopes}\n{}",
                                    escape_display(&record.target)
                                ));
                        });
                        row.col(|ui| {
                            let message =
                                escape_display(&record.message).replace(['\r', '\n'], " ");
                            if ui
                                .add(Button::selectable(active, message).truncate())
                                .tooltip_above("Show log details")
                                .clicked()
                            {
                                self.selected = (!active).then_some(id);
                            }
                        });
                    });
                });
        });
        if previous != self.sort {
            self.dirty = true;
            self.filters.follow_tail = self.sort == ReflectedTableSort::INITIAL;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::SystemTime;

    #[test]
    fn full_height_logs_grow_with_the_pane_and_reserve_selected_details() {
        use eframe::egui::{Context, Pos2, RawInput, Rect, Vec2};
        let context = Context::default();
        let mut view = RunLogView::default();
        for _ in 0..100 {
            view.push(LogRecord {
                timestamp: SystemTime::UNIX_EPOCH,
                level: LogLevel::Info,
                target: Arc::from("test"),
                message: Arc::from("synthetic row"),
                fields: vec![],
                spans: vec![],
                file: None,
                line: None,
            });
        }
        let draw = |view: &mut RunLogView, height| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800., height))),
                    ..Default::default()
                },
                |ui| view.show_full_height(ui),
            );
            output.textures_delta.clear();
            view.drawn
        };
        let small = draw(&mut view, 320.);
        let large = draw(&mut view, 800.);
        assert!(large > small + 12, "{small} -> {large}");
        view.selected = Some(99);
        let details = draw(&mut view, 800.);
        assert!(
            small < details && details < large,
            "{small} < {details} < {large}"
        );
    }

    #[test]
    fn run_log_sort_keys_and_copy_follow_the_display_order() {
        let mut view = RunLogView::default();
        for (seconds, level, name, message) in [
            (2, LogLevel::Info, "b", "second"),
            (1, LogLevel::Error, "a", "first"),
            (2, LogLevel::Warn, "c", "last"),
        ] {
            view.push(LogRecord {
                timestamp: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds),
                level,
                message: Arc::from(message),
                target: Arc::from("test"),
                fields: vec![],
                spans: vec![teamy_tracing::capture::LogSpan {
                    name: Arc::from(name),
                    fields: vec![],
                }],
                file: None,
                line: None,
            });
        }
        view.sort_rows();
        assert_eq!(view.visible, [1, 0, 2]);
        for (column, ids) in [(1, [0, 2, 1]), (2, [1, 0, 2]), (3, [1, 2, 0])] {
            view.sort.column = column;
            view.dirty = true;
            view.sort_rows();
            assert_eq!(view.visible, ids);
        }
        let text = view.filtered_text();
        assert!(text.find("last").unwrap() < text.find("second").unwrap());
    }

    #[test]
    fn run_log_filters_and_eviction_track_the_same_record() {
        let mut view = RunLogView::default();
        let log = |level, message: &str| LogRecord {
            timestamp: SystemTime::now(),
            level,
            message: Arc::from(message),
            target: Arc::from("test"),
            fields: vec![],
            spans: vec![],
            file: None,
            line: None,
        };
        view.push(log(LogLevel::Trace, "trace sample"));
        view.push(log(LogLevel::Info, "visible sample"));
        assert_eq!(view.visible, [1]);
        assert!(view.filtered_text().contains("visible sample"));
        assert!(!view.filtered_text().contains("trace sample"));
        view.trace();
        assert_eq!(view.visible, [0, 1]);
        view.selected = Some(1);
        view.filters.filter = "VISIBLE".to_owned();
        view.reindex();
        for _ in 0..RunLogView::CAPACITY - 1 {
            view.push(log(LogLevel::Trace, "background"));
        }
        assert_eq!(view.visible, [1]);
        assert_eq!(view.selected, Some(1));
        view.push(log(LogLevel::Info, "visible again"));
        assert_eq!(view.selected, None);
        assert_eq!(view.visible, [RunLogView::CAPACITY + 1]);
    }
}

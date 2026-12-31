use crate::inventory_table::show_inventory_table;
use crate::portal_log_ui::level_label;
use crate::portal_log_ui::level_text;
use crate::portal_log_ui::log_record_text;
use crate::portal_log_ui::log_scopes;
use crate::portal_log_ui::log_time_text;
use crate::portal_log_ui::show_record;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_ui_shell::reflected_table_column_widths::ReflectedTableColumnWidths;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use cloud_terrastodon_ui_shell::table_column_layout::TableColumnLayout;
use cloud_terrastodon_ui_shell::table_column_order::TableColumnOrder;
use cloud_terrastodon_ui_shell::table_column_spec::TableColumnSpec;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Panel;
use eframe::egui::Rangef;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use egui_extras::Column;
use std::collections::VecDeque;
use teamy_tracing::capture::LogLevel;
use teamy_tracing::capture::LogRecord;
use teamy_tracing::gui::LogView;
use teamy_tracing::gui::escape_display;

const RUN_LOG_COLUMNS_ID: &str = "run-log-columns";
const RUN_LOG_COLUMN_DEFS: [(&str, &str, f32, bool); 4] = [
    ("time", "Time", 98.0, false),
    ("level", "Level", 60.0, false),
    ("scopes", "Scopes", 146.0, false),
    ("message", "Message", 110.0, true),
];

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

    pub(crate) fn with_minimum_level(minimum_level: LogLevel) -> Self {
        Self {
            filters: LogView {
                minimum_level,
                ..Default::default()
            },
            ..Self::default()
        }
    }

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
        let columns_id = Id::new(RUN_LOG_COLUMNS_ID);
        let default_keys = RUN_LOG_COLUMN_DEFS.map(|(key, _, _, _)| key);
        let mut ordered_keys =
            TableColumnOrder::load(ui.ctx(), columns_id).reconcile(&default_keys);
        let mut saved_widths = ReflectedTableColumnWidths::load(ui.ctx(), columns_id);
        let default_order: Vec<String> = default_keys.iter().map(|key| (*key).to_owned()).collect();
        ui.horizontal_wrapped(|ui| {
            ui.weak(count);
            if ui
                .add_enabled(!self.visible.is_empty(), Button::new("Copy filtered"))
                .tooltip_above("Copy every matching log, including details and offscreen rows")
                .clicked()
            {
                ui.ctx().copy_text(self.filtered_text());
            }
            if (ordered_keys != default_order || saved_widths.has_overrides())
                && ui
                    .small_button("Reset columns")
                    .tooltip_above("Restore default log column order and widths")
                    .clicked()
            {
                TableColumnOrder::reset(ui.ctx(), columns_id);
                ReflectedTableColumnWidths::reset(ui.ctx(), columns_id);
                ordered_keys = default_order;
                saved_widths = ReflectedTableColumnWidths::default();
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
        let ordered_columns: Vec<usize> = ordered_keys
            .iter()
            .filter_map(|key| {
                RUN_LOG_COLUMN_DEFS
                    .iter()
                    .position(|(def_key, _, _, _)| *def_key == key.as_str())
            })
            .collect();
        let specs: Vec<TableColumnSpec<'_>> = ordered_columns
            .iter()
            .map(|&source_idx| {
                let (key, label, width, remainder) = RUN_LOG_COLUMN_DEFS[source_idx];
                let spec = TableColumnSpec::new(key, label, width);
                if remainder {
                    spec.fill_remainder()
                } else {
                    spec
                }
            })
            .collect();
        let item_spacing_x = ui.spacing().item_spacing.x;
        let column_layout = TableColumnLayout::compute(
            &specs,
            &saved_widths,
            ui.available_width(),
            56.0,
            item_spacing_x,
        );
        let mut header_rects = Vec::with_capacity(column_layout.visible_indices().len());
        let mut all_collapsed_rect = None;
        let mut header_reorder = None;
        let table_top = ui.next_widget_position().y;
        let mut table_bottom = table_top + HEADER_HEIGHT;
        show_inventory_table(ui, |table| {
            let mut table = table
                .id_salt("log-rows")
                .resizable(false)
                .stick_to_bottom(self.filters.follow_tail)
                .min_scrolled_height(body_height)
                .max_scroll_height(body_height)
                .column(Column::exact(56.0).resizable(false).clip(true));
            if column_layout.visible_indices().is_empty() {
                table = table.column(
                    Column::exact(TableColumnLayout::ALL_COLLAPSED_ANCHOR_WIDTH).resizable(false),
                );
            } else {
                for &col_idx in column_layout.visible_indices() {
                    table = table.column(
                        Column::exact(column_layout.width_at(col_idx))
                            .resizable(false)
                            .clip(true),
                    );
                }
            }
            if jump {
                // Set the viewport before virtualized rows are selected. A scroll-to-row
                // animation would keep chasing the tail during high-volume logging.
                let content = (ROW_HEIGHT + spacing) * self.visible.len() as f32 - spacing;
                table = table.vertical_scroll_offset((content - body_height).max(0.0));
            }
            let table_response = table
                .header(HEADER_HEIGHT, |mut header| {
                    header.col(|_| {});
                    if column_layout.visible_indices().is_empty() {
                        header.col(|ui| {
                            all_collapsed_rect = Some(column_layout.show_all_collapsed_header(ui));
                        });
                    } else {
                        for (visible_pos, &col_idx) in
                            column_layout.visible_indices().iter().enumerate()
                        {
                            let source_idx = ordered_columns[col_idx];
                            let spec = specs[col_idx];
                            header.col(|ui| {
                                let (rect, dropped) = column_layout.show_header_cell(
                                    ui,
                                    columns_id,
                                    visible_pos,
                                    spec,
                                    source_idx,
                                    &mut self.sort,
                                    sort_id,
                                    None,
                                );
                                header_rects.push(rect);
                                if let Some(dropped) = dropped {
                                    header_reorder = Some(dropped);
                                }
                            });
                        }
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
                        if column_layout.visible_indices().is_empty() {
                            row.col(|_| {});
                        } else {
                            for &col_idx in column_layout.visible_indices() {
                                let source_idx = ordered_columns[col_idx];
                                row.col(|ui| match source_idx {
                                    0 => {
                                        ui.add(
                                            eframe::egui::Label::new(log_time_text(record))
                                                .truncate(),
                                        );
                                    }
                                    1 => {
                                        ui.label(level_label(ui, record.level));
                                    }
                                    2 => {
                                        let scopes = log_scopes(record);
                                        ui.add(eframe::egui::Label::new(&scopes).truncate())
                                            .tooltip_above(format!(
                                                "{scopes}\n{}",
                                                escape_display(&record.target)
                                            ));
                                    }
                                    _ => {
                                        let message = escape_display(&record.message)
                                            .replace(['\r', '\n'], " ");
                                        if ui
                                            .add(Button::selectable(active, message).truncate())
                                            .tooltip_above("Show log details")
                                            .clicked()
                                        {
                                            self.selected = (!active).then_some(id);
                                        }
                                    }
                                });
                            }
                        }
                    });
                });
            table_bottom = table_response
                .inner_rect
                .bottom()
                .max(table_top + HEADER_HEIGHT);
        });
        let _ = column_layout.finish_resize_overlay(
            ui,
            columns_id,
            &specs,
            &header_rects,
            all_collapsed_rect,
            Rangef::new(table_top, table_bottom),
            item_spacing_x,
            &mut saved_widths,
        );
        if let Some((source_key, target_key, before)) = header_reorder
            && TableColumnOrder::reorder_key(&mut ordered_keys, &source_key, &target_key, before)
        {
            TableColumnOrder::save(
                ui.ctx(),
                columns_id,
                &TableColumnOrder { keys: ordered_keys },
            );
        }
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
        use eframe::egui::Context;
        use eframe::egui::Pos2;
        use eframe::egui::RawInput;
        use eframe::egui::Rect;
        use eframe::egui::Vec2;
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

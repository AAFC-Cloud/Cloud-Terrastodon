use crate::portal_log_ui::{log_record_text, log_time_text, show_record};
use eframe::egui::{Button, ComboBox, RichText, ScrollArea, Ui};
use std::collections::VecDeque;
use teamy_tracing::capture::{LogLevel, LogRecord};
use teamy_tracing::gui::{LogView, escape_display};

/// A per-run log window. Sequence numbers survive eviction and filtering.
/// Layout only visits the visible rows. Full reports are rendered on demand.
pub(crate) struct RunLogView {
    records: VecDeque<LogRecord>,
    first: usize,
    visible: VecDeque<usize>,
    selected: Option<usize>,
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
            }
            if self.selected == Some(self.first) {
                self.selected = None;
            }
            self.records.pop_front();
            self.first += 1;
        }
        if self.filters.matches(&record) {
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

    fn filtered_text(&self) -> String {
        self.visible
            .iter()
            .map(|id| log_record_text(&self.records[*id - self.first]))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Filter");
            changed |= ui.text_edit_singleline(&mut self.filters.filter).changed();
            ComboBox::from_id_salt("minimum_log_level")
                .selected_text(format!("{:?}", self.filters.minimum_level))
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
                                format!("{level:?}"),
                            )
                            .changed();
                    }
                });
            ui.checkbox(&mut self.filters.follow_tail, "Follow latest");
        });
        if changed {
            self.reindex();
        }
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
                .on_hover_text("Copy every matching log, including details and offscreen rows")
                .clicked()
            {
                ui.ctx().copy_text(self.filtered_text());
            }
        });
        let height = ui.spacing().interact_size.y.max(
            ui.text_style_height(&eframe::egui::TextStyle::Button)
                + 2.0 * ui.spacing().button_padding.y,
        );
        let _range = ScrollArea::vertical()
            .id_salt("log-rows")
            .max_height(164.0)
            .min_scrolled_height(164.0)
            .stick_to_bottom(self.filters.follow_tail)
            .show_rows(ui, height, self.visible.len(), |ui, range| {
                for index in range.clone() {
                    let id = self.visible[index];
                    let record = &self.records[id - self.first];
                    let color = match record.level {
                        LogLevel::Trace | LogLevel::Debug => ui.visuals().weak_text_color(),
                        LogLevel::Info => ui.visuals().text_color(),
                        LogLevel::Warn => ui.visuals().warn_fg_color,
                        LogLevel::Error => ui.visuals().error_fg_color,
                    };
                    let message = escape_display(&record.message).replace(['\r', '\n'], " ");
                    let text = RichText::new(format!(
                        "{}  {:?}  {message}",
                        log_time_text(record),
                        record.level
                    ))
                    .color(color);
                    let active = self.selected == Some(id);
                    let response = ui
                        .push_id(id, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("Copy")
                                    .on_hover_text("Copy this log with details")
                                    .clicked()
                                {
                                    ui.ctx().copy_text(log_record_text(record));
                                }
                                ui.add_sized(
                                    [ui.available_width(), height],
                                    Button::selectable(active, text).truncate(),
                                )
                            })
                            .inner
                        })
                        .inner;
                    if response.clicked() {
                        self.selected = (!active).then_some(id);
                    }
                }
                range.len()
            });
        #[cfg(test)]
        {
            self.drawn = _range.inner;
        }
        if let Some(id) = self.selected {
            ui.separator();
            ScrollArea::vertical()
                .id_salt(("log-detail", id))
                .max_height(180.0)
                .min_scrolled_height(60.0)
                .show(ui, |ui| {
                    show_record(ui, &self.records[id - self.first]);
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::SystemTime;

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

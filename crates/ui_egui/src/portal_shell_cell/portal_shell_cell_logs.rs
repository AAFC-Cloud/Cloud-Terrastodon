use eframe::egui::CollapsingHeader;
use eframe::egui::Ui;
use std::num::NonZeroUsize;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use teamy_tracing::capture::LogBuffer;
use teamy_tracing::capture::LogValue;
use teamy_tracing::gui::LogView;
use tracing::Span;
use tracing::info_span;

/// Keeps the logs emitted inside one notebook run's execution span.
pub(super) struct PortalShellCellLogs {
    run_id: u64,
    cursor: usize,
    records: LogBuffer,
    has_records: bool,
    complete: bool,
    view: LogView,
}

impl PortalShellCellLogs {
    const SPAN_NAME: &str = "shell_cell";

    pub fn new(cursor: usize) -> Self {
        static NEXT_RUN_ID: AtomicU64 = AtomicU64::new(0);
        Self {
            run_id: NEXT_RUN_ID.fetch_add(1, Ordering::Relaxed),
            cursor,
            records: LogBuffer::bounded(NonZeroUsize::MIN.saturating_add(2_047)),
            has_records: false,
            complete: false,
            view: LogView::default(),
        }
    }

    pub fn span(&self, cell_id: u64) -> Span {
        info_span!(
            PortalShellCellLogs::SPAN_NAME,
            cell_id,
            run_id = self.run_id
        )
    }

    pub fn poll(&mut self, capture: &LogBuffer, complete: bool) {
        if self.complete {
            return;
        }
        let run_id = self.run_id.to_string();
        for record in capture.records_since(&mut self.cursor) {
            if record.spans.iter().any(|span| {
                span.name.as_ref() == Self::SPAN_NAME
                    && span.fields.iter().any(|(name, value)| {
                        name == "run_id" && matches!(value, LogValue::Text(text) if text == &run_id)
                    })
            }) {
                self.records.push(record);
                self.has_records = true;
            }
        }
        self.complete = complete;
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if self.has_records {
            ui.separator();
            CollapsingHeader::new("Logs")
                .default_open(true)
                .show(ui, |ui| {
                    ui.set_max_height(220.0);
                    ui.push_id(self.run_id, |ui| self.view.show(ui, &self.records));
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::SystemTime;
    use teamy_tracing::capture::LogLevel;
    use teamy_tracing::capture::LogRecord;
    use teamy_tracing::capture::LogSpan;

    #[test]
    fn cell_runs_keep_only_their_own_logs_after_global_history_is_cleared() {
        let capture = LogBuffer::new();
        let mut first = PortalShellCellLogs::new(0);
        let mut second = PortalShellCellLogs::new(0);
        for (run_id, message) in [
            (None, "unrelated"),
            (Some(first.run_id), "first"),
            (Some(second.run_id), "second"),
        ] {
            capture.push(LogRecord {
                timestamp: SystemTime::now(),
                level: LogLevel::Info,
                target: Arc::from("test"),
                message: Arc::from(message),
                fields: Vec::new(),
                spans: run_id
                    .into_iter()
                    .map(|run_id| LogSpan {
                        name: Arc::from(PortalShellCellLogs::SPAN_NAME),
                        fields: vec![("run_id".to_owned(), LogValue::Text(run_id.to_string()))],
                    })
                    .collect(),
                file: None,
                line: None,
            });
        }
        first.poll(&capture, false);
        second.poll(&capture, true);
        first.poll(&capture, true);
        let mut end = 0;
        assert_eq!(capture.records_since(&mut end).len(), 3);
        capture.acknowledge_through(end);
        for (logs, message) in [(first, "first"), (second, "second")] {
            let retained = logs.records.records_since(&mut 0);
            assert_eq!(retained.len(), 1);
            assert_eq!(retained[0].message.as_ref(), message);
        }
    }

    #[test]
    fn cell_logs_starting_at_tail_cursor_skip_older_records_and_capture_new_ones() {
        let capture = LogBuffer::new();
        for index in 0..5 {
            capture.push(LogRecord {
                timestamp: SystemTime::now(),
                level: LogLevel::Info,
                target: Arc::from("test"),
                message: Arc::from(format!("historical-{index}")),
                fields: Vec::new(),
                spans: Vec::new(),
                file: None,
                line: None,
            });
        }
        let mut tail = 0;
        let _ = capture.records_since(&mut tail);
        let mut logs = PortalShellCellLogs::new(tail);
        capture.push(LogRecord {
            timestamp: SystemTime::now(),
            level: LogLevel::Info,
            target: Arc::from("test"),
            message: Arc::from("new-run-record"),
            fields: Vec::new(),
            spans: vec![LogSpan {
                name: Arc::from(PortalShellCellLogs::SPAN_NAME),
                fields: vec![("run_id".to_owned(), LogValue::Text(logs.run_id.to_string()))],
            }],
            file: None,
            line: None,
        });
        logs.poll(&capture, true);
        let retained = logs.records.records_since(&mut 0);
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].message.as_ref(), "new-run-record");
    }
}

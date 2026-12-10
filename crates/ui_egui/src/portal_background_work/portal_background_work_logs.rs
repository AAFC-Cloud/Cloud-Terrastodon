use cloud_terrastodon_command::app_work::AppWorkId;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use eframe::egui::Ui;
use std::num::NonZeroUsize;
use teamy_tracing::capture::LogBuffer;
use teamy_tracing::capture::LogValue;
use teamy_tracing::gui::LogView;

/// Keeps the tracing records emitted inside one background job's `background_work` span.
pub(crate) struct PortalBackgroundWorkLogs {
    work_id: AppWorkId,
    work_id_text: String,
    description: String,
    cursor: usize,
    records: LogBuffer,
    has_records: bool,
    view: LogView,
}

impl PortalBackgroundWorkLogs {
    pub(crate) fn new(work_id: AppWorkId, description: String) -> Self {
        Self {
            work_id,
            work_id_text: work_id.to_string(),
            description,
            cursor: 0,
            records: LogBuffer::bounded(NonZeroUsize::MIN.saturating_add(2_047)),
            has_records: false,
            view: LogView::default(),
        }
    }

    pub(crate) fn work_id(&self) -> AppWorkId {
        self.work_id
    }

    pub(crate) fn work_id_text(&self) -> &str {
        &self.work_id_text
    }

    pub(crate) fn description(&self) -> &str {
        &self.description
    }

    pub(crate) fn has_records(&self) -> bool {
        self.has_records
    }

    pub(crate) fn poll(&mut self, capture: &LogBuffer) {
        for record in capture.records_since(&mut self.cursor) {
            if record.spans.iter().any(|span| {
                span.name.as_ref() == AppWorkTracker::SPAN_NAME
                    && span.fields.iter().any(|(name, value)| {
                        name == AppWorkTracker::WORK_ID_FIELD
                            && matches!(value, LogValue::Text(text) if text == &self.work_id_text)
                    })
            }) {
                self.records.push(record);
                self.has_records = true;
            }
        }
    }

    pub(crate) fn show_view(&mut self, ui: &mut Ui) {
        ui.push_id(("background-work-logs", self.work_id), |ui| {
            self.view.show(ui, &self.records);
        });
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
    fn background_work_logs_keep_only_records_for_selected_work_id() {
        let capture = LogBuffer::new();
        let first_id = AppWorkId::new();
        let second_id = AppWorkId::new();
        for (work_id, message) in [
            (None, "unrelated"),
            (Some(first_id), "first message"),
            (Some(second_id), "second message"),
        ] {
            capture.push(LogRecord {
                timestamp: SystemTime::now(),
                level: LogLevel::Info,
                target: Arc::from("test"),
                message: Arc::from(message),
                fields: Vec::new(),
                spans: work_id
                    .into_iter()
                    .map(|work_id| LogSpan {
                        name: Arc::from(AppWorkTracker::SPAN_NAME),
                        fields: vec![(
                            AppWorkTracker::WORK_ID_FIELD.to_owned(),
                            LogValue::Text(work_id.to_string()),
                        )],
                    })
                    .collect(),
                file: None,
                line: None,
            });
        }

        let mut logs = PortalBackgroundWorkLogs::new(first_id, "First job".to_owned());
        logs.poll(&capture);
        assert!(logs.has_records());

        let mut end = 0;
        assert_eq!(capture.records_since(&mut end).len(), 3);
        capture.acknowledge_through(end);

        let retained = logs.records.records_since(&mut 0);
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].message.as_ref(), "first message");
    }
}

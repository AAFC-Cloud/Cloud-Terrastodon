use super::notebook_cell_preview::show_cell_preview;
use crate::portal_log_ui::level_color;
use crate::portal_log_ui::level_text;
use crate::response_tooltip::ResponseTooltip;
use crate::run_log_view::RunLogView;
use cloud_terrastodon_shell::NotebookCellOutputShowArgs;
use eframe::egui::Align;
use eframe::egui::FontId;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::collapsing_header::CollapsingState;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use teamy_tracing::capture::LogBuffer;
use teamy_tracing::capture::LogLevel;
use teamy_tracing::capture::LogValue;
use tracing::Span;
use tracing::info_span;

/// Keeps the logs emitted inside one notebook run's execution span.
pub(super) struct NotebookCellLogs {
    run_id: u64,
    cursor: usize,
    complete: bool,
    view: RunLogView,
    // Count the entire run, including records evicted from the bounded view.
    counts: [(LogLevel, usize); 5],
}

impl NotebookCellLogs {
    const SPAN_NAME: &str = "shell_cell";

    pub fn new(cursor: usize) -> Self {
        static NEXT_RUN_ID: AtomicU64 = AtomicU64::new(0);
        Self {
            run_id: NEXT_RUN_ID.fetch_add(1, Ordering::Relaxed),
            cursor,
            complete: false,
            view: RunLogView::with_minimum_level(LogLevel::Debug),
            counts: [
                LogLevel::Trace,
                LogLevel::Debug,
                LogLevel::Info,
                LogLevel::Warn,
                LogLevel::Error,
            ]
            .map(|level| (level, 0)),
        }
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn span(&self, cell_id: u64) -> Span {
        info_span!(NotebookCellLogs::SPAN_NAME, cell_id, run_id = self.run_id)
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
                if let Some((_, count)) = self
                    .counts
                    .iter_mut()
                    .find(|(level, _)| *level == record.level)
                {
                    *count += 1;
                }
                self.view.push(record);
            }
        }
        self.complete = complete;
    }

    pub fn show(logs: Option<&mut Self>, ui: &mut Ui, command: NotebookCellOutputShowArgs) {
        ui.separator();
        let id = command.cell.to_string();
        let font = FontId::monospace(11.5);
        let id_width = ui
            .painter()
            .layout_no_wrap(id.clone(), font.clone(), ui.visuals().hyperlink_color)
            .size()
            .x;
        let cell_link = |ui: &mut Ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
                if ui
                    .link(RichText::new(&id).font(font.clone()))
                    .tooltip_above(format!(
                        "Copy command to inspect this cell’s result\n{}",
                        command.command()
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(command.command());
                }
            });
        };
        let header = |ui: &mut Ui, counts: &[(LogLevel, usize)]| {
            let mut clicked = false;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let row = |ui: &mut Ui| {
                    if counts.is_empty() {
                        ui.add(
                            Label::new(RichText::new("No logs emitted for this cell").weak())
                                .wrap(),
                        );
                    } else {
                        clicked = ui.add(Label::new("Logs").sense(Sense::click())).clicked();
                        for &(level, count) in counts {
                            let text = format!("{} {count}", level_text(level));
                            let label = RichText::new(text).small().color(level_color(ui, level));
                            clicked |= ui
                                .add(Label::new(label).extend().sense(Sense::click()))
                                .tooltip_above(
                                    "Total for this run, including filtered and evicted records",
                                )
                                .clicked();
                        }
                    }
                    if ui.available_width() >= id_width {
                        cell_link(ui);
                        true
                    } else {
                        false
                    }
                };
                let inline = if counts.is_empty() {
                    ui.horizontal(row)
                } else {
                    ui.horizontal_wrapped(row)
                }
                .inner;
                if !inline {
                    ui.horizontal(cell_link);
                }
            });
            clicked
        };
        if let Some(logs) = logs.filter(|logs| !logs.view.is_empty()) {
            let resize_id = ui.make_persistent_id("log-height");
            let mut clicked = false;
            let mut response = CollapsingState::load_with_default_open(
                ui.ctx(),
                ui.make_persistent_id("cell-logs"),
                false,
            )
            .show_header(ui, |ui| clicked = header(ui, &logs.counts));
            if clicked {
                response.toggle();
            }
            response.body(|ui| {
                show_cell_preview(
                    ui,
                    resize_id,
                    "logs-grip",
                    260.0,
                    "Resize logs",
                    |ui, height| {
                        ui.set_height(height);
                        ui.push_id(logs.run_id, |ui| logs.view.show_full_height(ui));
                    },
                );
            });
        } else {
            header(ui, &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::SystemTime;
    use teamy_tracing::capture::LogRecord;
    use teamy_tracing::capture::LogSpan;

    #[test]
    fn empty_logs_copy_the_address_of_the_selected_cell() {
        use eframe::egui::Context;
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use eframe::egui::OutputCommand;
        use eframe::egui::PointerButton;
        use eframe::egui::Pos2;
        use eframe::egui::RawInput;
        use eframe::egui::Shape;
        let ctx = Context::default();
        let args = NotebookCellOutputShowArgs {
            pid: None,
            cell: Default::default(),
            notebook: Some(Default::default()),
        };
        let draw = |events| {
            let mut frame = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    NotebookCellLogs::show(None, ui, args.clone());
                },
            );
            frame.textures_delta.clear();
            frame
        };
        let frame = draw(vec![]);
        let position = |label: &str| -> Pos2 {
            frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let pos = position(&args.cell.to_string());
        assert!(pos.x > position("No logs emitted for this cell").x);
        let click = |pressed| {
            draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ])
        };
        click(true);
        assert!(
            click(false)
                .platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd, OutputCommand::CopyText(text) if text == &args.command()))
        );
    }

    #[test]
    fn logs_label_toggles_counted_resizable_preview() {
        use super::super::notebook_interaction_tests::button;
        use super::super::notebook_interaction_tests::draw;
        use super::super::notebook_interaction_tests::find;
        use eframe::egui::Context;
        use eframe::egui::Event;
        use eframe::egui::Id;
        use eframe::egui::vec2;
        let capture = LogBuffer::new();
        let mut logs = NotebookCellLogs::new(0);
        for level in [LogLevel::Debug, LogLevel::Debug, LogLevel::Info] {
            capture.push(LogRecord {
                timestamp: SystemTime::now(),
                level,
                target: Arc::from("test"),
                message: Arc::from("synthetic event"),
                fields: vec![],
                spans: vec![LogSpan {
                    name: Arc::from(NotebookCellLogs::SPAN_NAME),
                    fields: vec![("run_id".into(), LogValue::Text(logs.run_id.to_string()))],
                }],
                file: None,
                line: None,
            });
        }
        logs.poll(&capture, true);
        let args = NotebookCellOutputShowArgs {
            pid: None,
            notebook: Some(Default::default()),
            cell: Default::default(),
        };
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.);
        let mut frame = |events| {
            let mut grip = Id::NULL;
            let output = draw(&ctx, events, |ui| {
                grip = ui.make_persistent_id("log-height").with("logs-grip");
                NotebookCellLogs::show(Some(&mut logs), ui, args.clone());
            });
            (output, ctx.read_response(grip).map(|r| r.rect.center()))
        };
        let (closed, grip) = frame(vec![]);
        assert!(grip.is_none());
        for label in ["TRACE 0", "DEBUG 2", "INFO 1", "WARN 0", "ERROR 0"] {
            find(&closed, label);
        }
        let pos = find(&closed, "Logs");
        frame(button(pos, true));
        frame(button(pos, false));
        let (open, grip) = frame(vec![]);
        find(&open, "synthetic event");
        let start = grip.unwrap();
        let end = start + vec2(0., 50.);
        frame(button(start, true));
        frame(vec![Event::PointerMoved(end)]);
        frame(button(end, false));
        assert!((frame(vec![]).1.unwrap().y - end.y).abs() <= 1.);
        frame(button(pos, true));
        frame(button(pos, false));
        assert!(frame(vec![]).1.is_none());
    }

    #[test]
    fn trace_log_view_large_cell() {
        use eframe::egui::Context;
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use eframe::egui::OutputCommand;
        use eframe::egui::PointerButton;
        use eframe::egui::Pos2;
        use eframe::egui::RawInput;
        use eframe::egui::Rect;
        use eframe::egui::Shape;
        use eframe::egui::vec2;
        let capture = LogBuffer::new();
        let mut logs = NotebookCellLogs::new(0);
        logs.view.trace();
        for i in 0..2_000 {
            capture.push(LogRecord {
                timestamp: SystemTime::now(),
                level: LogLevel::Trace,
                target: Arc::from("teamy_transcriber"),
                message: Arc::from(format!("microphone frame {i}")),
                fields: Vec::new(),
                spans: vec![LogSpan {
                    name: Arc::from(NotebookCellLogs::SPAN_NAME),
                    fields: vec![("run_id".into(), LogValue::Text(logs.run_id.to_string()))],
                }],
                file: None,
                line: None,
            });
        }
        logs.poll(&capture, false);
        let ctx = Context::default();
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 500.0))),
                    ..Default::default()
                },
                |ui| logs.view.show(ui),
            );
            output.textures_delta.clear();
            output
        };
        frame(vec![]);
        let start = std::time::Instant::now();
        for _ in 0..5 {
            frame(vec![]);
        }
        eprintln!("5 frames, 2000 trace records: {:?}", start.elapsed());
        let output = frame(vec![]);
        assert!(output.shapes.iter().any(|clipped| matches!(&clipped.shape, Shape::Text(text) if text.galley.text() == "microphone frame 1999" && clipped.clip_rect.contains(text.visual_bounding_rect().center()))), "the log table should open at the newest message");
        for label in ["Copy", "Copy filtered"] {
            let pos = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text)
                        if text.galley.text() == label
                            && clipped
                                .clip_rect
                                .contains(text.visual_bounding_rect().center()) =>
                    {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("log copy button");
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(pos), button(true)]);
            let clicked = frame(vec![button(false)]);
            let copied = clicked
                .platform_output
                .commands
                .iter()
                .find_map(|cmd| match cmd {
                    OutputCommand::CopyText(text) => Some(text),
                    _ => None,
                })
                .expect("copy response");
            assert!(copied.contains("teamy_transcriber"));
            assert!(copied.contains("shell_cell"));
            assert_eq!(
                copied.matches("microphone frame ").count(),
                if label == "Copy" { 1 } else { 2000 }
            );
        }
        assert!(logs.view.drawn > 0 && logs.view.drawn < 30);
        assert_eq!(logs.view.retained().len(), 2000);
    }

    #[test]
    fn cell_runs_keep_only_their_own_logs_after_global_history_is_cleared() {
        let capture = LogBuffer::new();
        let mut first = NotebookCellLogs::new(0);
        let mut second = NotebookCellLogs::new(0);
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
                        name: Arc::from(NotebookCellLogs::SPAN_NAME),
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
            let retained = logs.view.retained();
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
        let mut logs = NotebookCellLogs::new(tail);
        capture.push(LogRecord {
            timestamp: SystemTime::now(),
            level: LogLevel::Info,
            target: Arc::from("test"),
            message: Arc::from("new-run-record"),
            fields: Vec::new(),
            spans: vec![LogSpan {
                name: Arc::from(NotebookCellLogs::SPAN_NAME),
                fields: vec![("run_id".to_owned(), LogValue::Text(logs.run_id.to_string()))],
            }],
            file: None,
            line: None,
        });
        logs.poll(&capture, true);
        let retained = logs.view.retained();
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].message.as_ref(), "new-run-record");
    }
}

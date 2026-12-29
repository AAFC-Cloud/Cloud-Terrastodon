use super::canvas_painter::CanvasPainter;
use super::canvas_textures::CanvasTextures;
use super::canvas_worker::CanvasWorker;
use crate::background_load;
use crate::format_timestamp::format_timestamp;
use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::CanvasExportRegion;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasRevision;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::vec2;
use eyre::Result;
use std::sync::mpsc::Receiver;

/// History and Export share one read-only selection. It never replaces the
/// live editor or its undo head. Drop a stale read when the selection changes.
#[derive(Default)]
pub(super) struct CanvasTimeline {
    rows: Option<Vec<CanvasRevision>>,
    history: Option<Receiver<Result<Vec<CanvasRevision>>>>,
    selected: Option<u64>,
    loading: Option<Receiver<Result<CanvasSnapshot>>>,
    requested: Option<u64>,
    snapshot: Option<CanvasSnapshot>,
    error: Option<String>,
    pub(super) current_view: bool,
}

impl CanvasTimeline {
    /// Reload the selected revision on demand. Never fall back to exporting
    /// the current head while an earlier revision is still loading.
    pub fn reopen(selected: Option<u64>, current_view: bool) -> Self {
        Self {
            selected,
            current_view,
            ..Self::default()
        }
    }

    pub fn selected_revision(&self) -> Option<u64> {
        self.selected
    }

    pub fn poll(&mut self, ui: &mut Ui, worker: &CanvasWorker, id: CanvasId) {
        if self.rows.is_none() && self.history.is_none() {
            let store = worker.store.clone();
            self.history = Some(background_load::launch(ui, move || store.history(id)));
        }
        if let Some(result) = background_load::receive(&mut self.history) {
            match result {
                Ok(rows) => self.rows = Some(rows),
                Err(e) => {
                    self.error = Some(format!("{e:#}"));
                    self.rows = Some(Vec::new());
                }
            }
        }
        if let Some(result) = background_load::receive(&mut self.loading)
            && self.requested.take() == self.selected
        {
            match result {
                Ok(snapshot) => self.snapshot = Some(snapshot),
                Err(e) => self.error = Some(format!("{e:#}")),
            }
        }
        // Only one disk read per editor. A burst of selection changes may
        // invalidate that result. Start just the latest request afterward.
        if self.loading.is_none()
            && self.snapshot.is_none()
            && self.error.is_none()
            && let Some(n) = self.selected
        {
            self.requested = Some(n);
            let store = worker.store.clone();
            self.loading = Some(background_load::launch(ui, move || {
                store.open_at(id, Some(n))
            }));
        }
        if let Some(message) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, message);
            if ui.button("Back to current revision").clicked() {
                *self = Self::default();
                ui.ctx().request_repaint();
            }
        }
    }

    pub fn return_to_head(&mut self) {
        if self.selected.take().is_some() {
            self.snapshot = None;
            self.error = None;
        }
    }

    fn select(&mut self, worker: &CanvasWorker, head: &CanvasSnapshot, number: u64) {
        let selected = (number != head.summary.revision.number).then_some(number);
        if self.selected == selected {
            return;
        }
        self.snapshot = None;
        self.error = None;
        self.selected = selected;
        worker.ctx.request_repaint();
    }

    pub fn source<'a>(&'a self, head: &'a CanvasSnapshot) -> Option<&'a CanvasSnapshot> {
        if self.selected.is_some() {
            self.snapshot.as_ref()
        } else {
            Some(head)
        }
    }

    pub fn picker(&mut self, ui: &mut Ui, worker: &CanvasWorker, head: &CanvasSnapshot) {
        let current = head.summary.revision.number;
        let active = self.selected.unwrap_or(current);
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Revision");
            ComboBox::from_id_salt("canvas-export-revision")
                .selected_text(if active == current {
                    format!("r{current}   Current")
                } else {
                    format!("r{active}   Earlier version")
                })
                .width(172.)
                .show_ui(ui, |ui| {
                    let Some(rows) = &self.rows else {
                        ui.spinner();
                        return;
                    };
                    ui.set_min_width(186.);
                    ScrollArea::vertical().max_height(208.).show_rows(
                        ui,
                        24.,
                        rows.len(),
                        |ui, range| {
                            for row in &rows[range] {
                                if ui
                                    .selectable_label(
                                        row.number == active,
                                        format!("r{}   {}", row.number, row.change),
                                    )
                                    .clicked()
                                {
                                    picked = Some(row.number);
                                    ui.close();
                                }
                            }
                        },
                    );
                });
            if active != current && ui.button(format!("Use current r{current}")).clicked() {
                picked = Some(current);
            }
        });
        if let Some(n) = picked {
            self.select(worker, head, n);
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &CanvasWorker,
        head: &CanvasSnapshot,
        textures: &mut CanvasTextures,
        ready: bool,
    ) -> Option<CanvasHistoryAction> {
        ui.label(RichText::new("Revision history").strong().size(22.));
        ui.label("Preview a revision or save a copy from Export. Restoring creates a new step you can undo.");
        ui.add_space(12.);
        let mut restore = None;
        let height = ui.available_height().max(180.);
        if ui.available_width() >= 635. {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(238., height),
                    Layout::top_down(Align::Min),
                    |ui| self.list(ui, worker, head),
                );
                ui.add_space(12.);
                ui.vertical(|ui| {
                    restore = self.preview(ui, head, textures, height - 82., ready);
                });
            });
        } else {
            restore = self.preview(ui, head, textures, (height * 0.37).clamp(68., 242.), ready);
            ui.add_space(6.);
            ui.separator();
            self.list(ui, worker, head);
        }
        restore
    }

    fn list(&mut self, ui: &mut Ui, worker: &CanvasWorker, head: &CanvasSnapshot) {
        let Some(rows) = &self.rows else {
            ui.spinner();
            return;
        };
        let current = head.summary.revision.number;
        let active = self.selected.unwrap_or(current);
        let mut picked = None;
        ScrollArea::vertical()
            .id_salt("canvas-timeline")
            .auto_shrink([false, false])
            .show_rows(ui, 50., rows.len(), |ui, range| {
                for row in &rows[range] {
                    let label = format!(
                        "r{}    {}{}\n{}",
                        row.number,
                        row.change,
                        if row.number == current {
                            "   ·   Current"
                        } else {
                            ""
                        },
                        format_timestamp(row.saved_at)
                    );
                    let size = vec2(ui.available_width(), 50.);
                    if ui
                        .add_sized(
                            size,
                            Button::selectable(active == row.number, label)
                                .wrap()
                                .right_text(""),
                        )
                        .clicked()
                    {
                        picked = Some(row.number);
                    }
                }
            });
        if let Some(n) = picked {
            self.select(worker, head, n);
        }
    }

    fn preview(
        &mut self,
        ui: &mut Ui,
        head: &CanvasSnapshot,
        textures: &mut CanvasTextures,
        height: f32,
        ready: bool,
    ) -> Option<CanvasHistoryAction> {
        let mut restore = None;
        let active = self.selected.unwrap_or(head.summary.revision.number);
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("r{active}"));
            if let Some(snapshot) = self.source(head) {
                ui.label(format!(
                    "{} {}",
                    snapshot.summary.elements,
                    if snapshot.summary.elements == 1 {
                        "element"
                    } else {
                        "elements"
                    }
                ));
                ui.add_space(6.);
            }
            ui.add(ShellCheckbox::new(&mut self.current_view, "Saved viewport"));
            if self.selected.is_some()
                && ui
                    .add_enabled(
                        ready && self.snapshot.is_some(),
                        Button::new(format!("Restore r{active}")),
                    )
                    .clicked()
            {
                restore = Some(CanvasHistoryAction::Restore(active));
            }
        });
        ui.add_space(8.);
        let (_, frame) = ui.allocate_space(vec2(ui.available_width().max(1.), height.max(48.)));
        ui.painter()
            .rect_filled(frame, 6, ui.visuals().faint_bg_color);
        if let Some(snapshot) = self.source(head) {
            let doc = &snapshot.document;
            let options = CanvasExportOptions {
                region: if self.current_view {
                    CanvasExportRegion::View
                } else {
                    CanvasExportRegion::All
                },
                ..Default::default()
            };
            let view = options.output_view(doc).unwrap_or(doc.viewport);
            CanvasPainter::preview(
                ui.make_persistent_id(("canvas-history", head.summary.id)),
                ui.painter(),
                frame.shrink(8.),
                view,
                doc,
                textures,
                None,
            );
            ui.add_space(6.);
            ui.weak(format!(
                "{}   ·   {}",
                snapshot.summary.revision.change,
                format_timestamp(snapshot.summary.revision.saved_at)
            ));
        } else if self.loading.is_some() {
            ui.spinner();
        }
        restore
    }
}

use super::canvas_dialog::CanvasDialog;
use super::canvas_editor::CanvasEditor;
use super::canvas_library::CanvasLibrary;
use super::canvas_view::CanvasView;
use super::canvas_worker::CanvasWorker;
use crate::app::MyApp;
use cloud_terrastodon_excalidraw::CanvasId;
use eframe::egui::Context;
use eframe::egui::Modal;
use eframe::egui::Ui;
use eframe::egui::ViewportCommand;
use std::time::Duration;

/// A regular close waits asynchronously for admitted saves. A conflict or
/// unfinished input needs the editor, including when its tab was closed.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CanvasClose {
    Ready,
    Saving,
    Review(CanvasId),
}

impl CanvasEditor {
    pub fn has_draft(&self) -> bool {
        self.conflict.is_some()
            || self.path.len() >= 2
            || match &self.dialog {
                Some(CanvasDialog::Label { value, original }) => value != original,
                Some(CanvasDialog::Text { value, edit, .. }) => {
                    let original = if *edit {
                        self.doc
                            .selected()
                            .and_then(|e| e.text.as_deref())
                            .unwrap_or_default()
                    } else {
                        ""
                    };
                    value != original
                }
                Some(CanvasDialog::Reference { address, .. }) => !address.trim().is_empty(),
                _ => false,
            }
    }
}

impl CanvasLibrary {
    pub(crate) fn show_saving(&mut self, ui: &Ui) {
        if self.closing {
            let modal = Modal::new(ui.id().with("canvas-closing")).show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Saving drawings…");
                });
                ui.button("Keep editing").clicked()
            });
            if modal.inner || modal.should_close() {
                self.closing = false;
            }
        }
    }

    pub(crate) fn has_draft(&self) -> bool {
        self.job.is_some()
            || self
                .editors
                .values()
                .any(|editor| editor.pending_save() || editor.has_draft())
    }

    pub(super) fn prepare_close(&mut self, worker: &CanvasWorker) -> CanvasClose {
        let mut pending = self.job.is_some();
        for editor in self.editors.values_mut() {
            editor.poll(&worker.ctx, &mut self.textures);
            editor.flush_view(worker);
            pending |= editor.saving || editor.busy;
        }
        if pending {
            return CanvasClose::Saving;
        }
        if let Some((&id, _)) = self.editors.iter().find(|(_, e)| e.has_draft()) {
            return CanvasClose::Review(id);
        }
        CanvasClose::Ready
    }
}

/// Return true while the canvas owns this close event. After all saves have
/// completed a fresh request still goes through the ordinary work-item guard.
/// Do not intercept a forced shutdown from the app's cancellation owner.
pub(crate) fn guard_window_close(app: &mut MyApp, ctx: &Context) -> bool {
    let requested = ctx.input(|i| i.viewport().close_requested());
    if (!requested && !app.canvases.closing) || app.executor.cancellation().is_cancelled() {
        return false;
    }
    // Logic also runs when minimized. Collect results even if the normal
    // drawing callback does not run during shutdown.
    super::canvas_library::poll(app, ctx);
    let worker = CanvasWorker::new(app, ctx);
    let state = app.canvases.prepare_close(&worker);
    app.canvases.closing = state == CanvasClose::Saving;
    if requested && state != CanvasClose::Ready {
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
    }
    match state {
        CanvasClose::Ready if requested => return false,
        CanvasClose::Ready => ctx.send_viewport_cmd(ViewportCommand::Close),
        CanvasClose::Saving => ctx.request_repaint_after(Duration::from_millis(60)),
        CanvasClose::Review(id) => {
            app.canvases.message =
                Some("Finish or cancel the unsaved drawing changes before closing.".to_owned());
            let target = CanvasView::Editor.target(id);
            if app.tabs.active() != &target {
                app.navigate_tab(target);
            }
            ctx.request_repaint();
        }
    }
    true
}

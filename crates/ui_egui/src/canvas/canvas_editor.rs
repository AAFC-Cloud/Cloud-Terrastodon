use super::canvas_change::CanvasChange;
use super::canvas_dialog::CanvasDialog;
use super::canvas_export_form::CanvasExportForm;
use super::canvas_gesture::CanvasGesture;
use super::canvas_paste::CanvasPaste;
use super::canvas_textures::CanvasTextures;
use super::canvas_timeline::CanvasTimeline;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use super::canvas_writer::CanvasWriter;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasSummary;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Context;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

/// Durable head plus a live drawing. Gestures use the live state immediately.
/// History, image insertion and durable writes run serially on a worker.
pub(super) struct CanvasEditor {
    pub doc: CanvasDocument,
    pub summary: CanvasSummary,
    writer: Arc<Mutex<CanvasWriter>>,
    changes: Vec<CanvasChange>,
    view_due: Option<Instant>,
    pub tool: CanvasTool,
    pub locked: bool,
    pub curved: bool,
    pub path: Vec<[f64; 2]>,
    pub gesture: Option<CanvasGesture>,
    pub dialog: Option<CanvasDialog>,
    pub focus: bool,
    pub busy: bool,
    pub saving: bool,
    pub conflict: Option<String>,
    pub error: Option<String>,
    /// An operation can fail after the last frame or while this tab is
    /// inactive. Keep the editor alive until the user can see the failure.
    pub unseen_failure: bool,
    pub last_visible: Instant,
    pub timeline: CanvasTimeline,
    pub export: CanvasExportForm,
    pub marking_paste: bool,
    pub pastes: VecDeque<CanvasPaste>,
}

impl CanvasEditor {
    pub fn new(snapshot: CanvasSnapshot) -> Self {
        Self {
            doc: snapshot.document.clone(),
            summary: snapshot.summary.clone(),
            writer: CanvasWriter::new(snapshot),
            changes: Vec::new(),
            view_due: None,
            tool: CanvasTool::Select,
            locked: false,
            curved: false,
            path: Vec::new(),
            gesture: None,
            dialog: None,
            focus: true,
            busy: false,
            saving: false,
            conflict: None,
            error: None,
            unseen_failure: false,
            last_visible: Instant::now(),
            timeline: CanvasTimeline::default(),
            export: CanvasExportForm::default(),
            marking_paste: false,
            pastes: VecDeque::new(),
        }
    }

    pub fn pending_save(&self) -> bool {
        self.saving || self.busy || self.view_due.is_some() || !self.changes.is_empty()
    }

    pub fn clean(&self) -> bool {
        !self.pending_save()
            && !self.unseen_failure
            && self.conflict.is_none()
            && self.dialog.is_none()
            && self.gesture.is_none()
            && self.path.is_empty()
    }

    pub fn act(&mut self, action: CanvasAction) {
        self.actions(&[action]);
    }

    pub fn actions(&mut self, actions: &[CanvasAction]) {
        if self.conflict.is_some() {
            return;
        }
        if self.busy
            && !actions.iter().all(|action| {
                matches!(action, CanvasAction::Fit { .. } | CanvasAction::View { .. })
            })
        {
            self.error = Some("Finish the pending operation before editing. You can pan, zoom or paste another image.".into());
            return;
        }
        match self.doc.apply(actions) {
            Ok(next) => {
                if next.same_content(&self.doc) {
                    if next.viewport != self.doc.viewport || next.selection != self.doc.selection {
                        self.mark_view();
                    }
                } else {
                    self.changes.push(CanvasChange::Save(
                        next.clone(),
                        CanvasAction::label(actions),
                    ));
                    self.view_due = None;
                }
                self.doc = next;
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    fn mark_view(&mut self) {
        self.view_due = Some(Instant::now() + Duration::from_millis(180));
    }

    pub fn view(&mut self, viewport: CanvasViewport) {
        if self.doc.viewport != viewport && viewport.validate().is_ok() {
            self.doc.viewport = viewport;
            self.mark_view();
        }
    }

    pub fn zoom(&mut self, factor: f64, point: Option<[f64; 2]>) {
        let mut view = self.doc.viewport;
        view.zoom_at(point.unwrap_or_else(|| view.size.map(|s| s * 0.5)), factor);
        self.view(view);
    }

    pub fn can_history(&self, action: CanvasHistoryAction) -> bool {
        if self.conflict.is_some()
            || self.gesture.is_some()
            || self.dialog.is_some()
            || !self.path.is_empty()
        {
            return false;
        }
        if self.busy || action.target(&self.summary.revision).is_ok() {
            return true;
        }
        if action != CanvasHistoryAction::Undo {
            return false;
        }
        // The first local edit is already undoable while its disk write is
        // pending. An automatic pane-size save alone is never an undo step.
        self.changes
            .iter()
            .any(|change| matches!(change, CanvasChange::Save(..)))
            || (self.saving
                && self.writer.lock().is_ok_and(|writer| {
                    writer.head.summary.revision.undo.is_some()
                        || !writer.head.document.same_content(&self.doc)
                }))
    }

    pub fn history_action(&mut self, action: CanvasHistoryAction) {
        if self.can_history(action) {
            self.special(CanvasChange::History(action));
        }
    }

    pub fn ready_for_transfer(&mut self) -> bool {
        if self.conflict.is_some() || self.dialog.is_some() {
            return false;
        }
        if !self.path.is_empty() || !matches!(self.gesture, None | Some(CanvasGesture::Pan { .. }))
        {
            self.error =
                Some("Finish the drawing gesture first. Press Enter to finish a path.".into());
            return false;
        }
        true
    }

    pub fn special(&mut self, change: CanvasChange) {
        if !self.ready_for_transfer() {
            return;
        }
        if !self.busy && self.view_due.take().is_some() {
            self.changes.push(CanvasChange::View(self.doc.clone()));
        }
        self.changes.push(change);
        self.busy = true;
    }

    /// Normal camera writes are debounced. Flush even a just-completed pan
    /// when closing, once any pending insertion has produced its new head.
    pub fn flush_view(&mut self, worker: &CanvasWorker) {
        if self.view_due.is_some() {
            self.view_due = Some(Instant::now());
        }
        self.finish(worker);
    }

    pub fn finish(&mut self, worker: &CanvasWorker) {
        if let Some(due) = self.view_due
            && !self.busy
            && self.conflict.is_none()
        {
            if due <= Instant::now() {
                self.changes.push(CanvasChange::View(self.doc.clone()));
                self.view_due = None;
            } else {
                worker
                    .ctx
                    .request_repaint_after(due.saturating_duration_since(Instant::now()));
            }
        }
        for change in self.changes.drain(..) {
            if let Err(e) = CanvasWriter::submit(&self.writer, worker, change) {
                self.conflict = Some(format!("{e:#}"));
                self.pastes.clear();
                self.busy = false;
                break;
            }
            self.saving = true;
        }
    }

    pub fn poll(&mut self, ctx: &Context, textures: &mut CanvasTextures) {
        if !self.saving {
            return;
        }
        let Ok(mut writer) = self.writer.lock() else {
            self.conflict = Some("Save worker stopped".into());
            self.saving = false;
            self.busy = false;
            return;
        };
        self.saving = writer.active;
        self.busy = writer.exclusive > 0;
        while self.pastes.len() > writer.pastes
            && let Some(preview) = self.pastes.pop_front()
        {
            preview.handoff(textures);
        }
        if self.summary.revision != writer.head.summary.revision {
            self.timeline = CanvasTimeline::default();
        }
        self.summary = writer.head.summary.clone();
        if writer.replace {
            let view = self.doc.viewport;
            self.doc = writer.head.document.clone();
            self.doc.viewport = view;
            writer.replace = false;
            self.focus = true;
        }
        if let Some(conflict) = &writer.conflict {
            self.conflict = Some(conflict.clone());
        }
        if let Some(notice) = writer.notice.take() {
            self.unseen_failure = true;
            self.error = Some(notice);
        }
        if self.saving {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

use super::canvas_change::CanvasChange;
use super::canvas_creation_style::CanvasCreationStyle;
use super::canvas_crop_mode::CanvasCropMode;
use super::canvas_dialog::CanvasDialog;
use super::canvas_export_form::CanvasExportForm;
use super::canvas_file_command::CanvasFileCommand;
use super::canvas_find::CanvasFind;
use super::canvas_gesture::CanvasGesture;
use super::canvas_history_hint::CanvasHistoryHint;
use super::canvas_paste::CanvasPaste;
use super::canvas_paste_scale::CanvasPasteScale;
use super::canvas_refresh::CanvasRefresh;
use super::canvas_style_keys::CanvasStyleKeys;
use super::canvas_textures::CanvasTextures;
use super::canvas_timeline::CanvasTimeline;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use super::canvas_writer::CanvasWriter;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasSummary;
use cloud_terrastodon_excalidraw::CanvasViewport;
use cloud_terrastodon_excalidraw::ExcalidrawElementId;
use eframe::egui::Id;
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
    pub head: CanvasRefresh<CanvasSummary>,
    writer: Arc<Mutex<CanvasWriter>>,
    changes: Vec<CanvasChange>,
    history_hint: Option<CanvasHistoryHint>,
    view_due: Option<Instant>,
    pub tool: CanvasTool,
    pub zen: bool,
    pub style_hidden: bool,
    pub creation_style: CanvasCreationStyle,
    pub style_preview: Option<CanvasAction>,
    pub locked: bool,
    pub curved: bool,
    pub path: Vec<[f64; 2]>,
    /// An interior vertex selected in the current path. This transient
    /// selection never changes the document or enters its undo history.
    bend: Option<(ExcalidrawElementId, usize)>,
    pub crop: Option<CanvasCropMode>,
    pub gesture: Option<CanvasGesture>,
    pub gesture_surface: Option<Id>,
    pub gesture_seen: bool,
    pub dialog: Option<CanvasDialog>,
    pub find: CanvasFind,
    pub style_keys: CanvasStyleKeys,
    pub copied_style_until: Option<Instant>,
    pub focus: bool,
    pub busy: bool,
    pub saving: bool,
    pub conflict: Option<String>,
    pub error: Option<String>,
    /// An operation can fail after the last frame or while this tab is
    /// inactive. Keep the editor alive until the user can see the failure.
    pub unseen_failure: bool,
    pub last_visible: Instant,
    pub visible_last_pass: bool,
    pub timeline: CanvasTimeline,
    pub export: CanvasExportForm,
    pub link_request: Option<PortalTabOpen>,
    pub file_request: Option<CanvasFileCommand>,
    pub pastes: VecDeque<CanvasPaste>,
    pub paste_scale: Arc<CanvasPasteScale>,
}

impl CanvasEditor {
    pub fn new(snapshot: CanvasSnapshot) -> Self {
        Self {
            doc: snapshot.document.clone(),
            summary: snapshot.summary.clone(),
            head: CanvasRefresh::fresh(),
            writer: CanvasWriter::new(snapshot),
            changes: Vec::new(),
            history_hint: None,
            view_due: None,
            tool: CanvasTool::Select,
            zen: false,
            style_hidden: false,
            creation_style: CanvasCreationStyle::default(),
            style_preview: None,
            locked: false,
            curved: false,
            path: Vec::new(),
            bend: None,
            crop: None,
            gesture: None,
            gesture_surface: None,
            gesture_seen: false,
            dialog: None,
            find: CanvasFind::default(),
            style_keys: CanvasStyleKeys::default(),
            copied_style_until: None,
            focus: true,
            busy: false,
            saving: false,
            conflict: None,
            error: None,
            unseen_failure: false,
            last_visible: Instant::now(),
            visible_last_pass: false,
            timeline: CanvasTimeline::default(),
            export: CanvasExportForm::default(),
            link_request: None,
            file_request: None,
            pastes: VecDeque::new(),
            paste_scale: Arc::default(),
        }
    }

    /// A recovery copy has the same element IDs but no saved selection.
    /// Resume unfinished input only in the live editor. It becomes its own
    /// undoable edit if the user decides to finish it.
    pub fn resume_input(&mut self, prior: Self) {
        if prior.dialog.is_none() && prior.path.is_empty() {
            return;
        }
        self.tool = prior.tool;
        self.locked = prior.locked;
        self.curved = prior.curved;
        self.path = prior.path;
        self.dialog = prior.dialog;
        self.act(CanvasAction::Select {
            ids: prior.doc.selection,
        });
        self.focus = true;
    }

    pub fn outdated(&self, candidate: &CanvasSummary) -> bool {
        self.clean()
            && candidate.revision.number >= self.summary.revision.number
            && !self.summary.same_head(candidate)
    }

    pub fn pending_save(&self) -> bool {
        self.saving || self.busy || self.view_due.is_some() || !self.changes.is_empty()
    }

    pub fn clean(&self) -> bool {
        !self.pending_save() && !self.unseen_failure && self.can_start_input()
    }

    pub fn set_zen(&mut self, enabled: bool) {
        self.zen = enabled;
        self.focus = true;
    }

    pub fn can_start_input(&self) -> bool {
        self.can_change_layout() && self.path.is_empty()
    }

    pub fn can_change_layout(&self) -> bool {
        self.conflict.is_none() && self.dialog.is_none() && self.gesture.is_none()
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
                matches!(
                    action,
                    CanvasAction::Fit { .. }
                        | CanvasAction::View { .. }
                        | CanvasAction::Reveal { .. }
                )
            })
        {
            self.error = Some("Finish the pending operation before editing. You can pan, zoom or paste another image.".into());
            return;
        }
        let mut insertion = Vec::new();
        if let [action] = actions {
            let extras = self.creation_style.insertion(&self.doc, action);
            if !extras.is_empty() {
                insertion.push(action.clone());
                insertion.extend(extras);
            }
        }
        let result = match &self.crop {
            Some(mode) => self
                .doc
                .apply_with_image_sizes(actions, |asset| mode.source_size(asset)),
            None if !insertion.is_empty() => self.doc.apply(&insertion),
            None => self.doc.apply(actions),
        };
        match result {
            Ok(next) => {
                let same_content = next.same_content(&self.doc);
                let selection_changed = next.selection != self.doc.selection;
                if !same_content
                    || selection_changed
                    || actions.iter().any(|action| {
                        matches!(
                            action,
                            CanvasAction::Select { .. }
                                | CanvasAction::SelectGroups { .. }
                                | CanvasAction::SelectArea { .. }
                                | CanvasAction::SelectAll
                        )
                    })
                {
                    let cropping = matches!(
                        actions,
                        [CanvasAction::Crop { .. }
                            | CanvasAction::ResetCrop
                            | CanvasAction::PanCrop { .. }
                            | CanvasAction::FlipImage { .. }]
                    );
                    self.reset_edit_targets(cropping);
                }
                if same_content {
                    if next.viewport != self.doc.viewport || selection_changed {
                        self.mark_view();
                    }
                } else {
                    self.find.invalidate();
                    self.history_hint = Some(CanvasHistoryHint::Edited);
                    self.changes.push(CanvasChange::Save(
                        next.clone(),
                        CanvasAction::label(actions),
                    ));
                    self.view_due = None;
                }
                if let [action] = actions {
                    self.creation_style.remember(&next, action);
                }
                if selection_changed || !same_content {
                    self.style_preview = None;
                }
                self.doc = next;
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Only the path and interior vertex that the user picked can be
    /// nudged or deleted as a point. Never reuse the index on a new path.
    pub fn active_bend(&self) -> Option<(usize, [f64; 2])> {
        let (id, index) = self.bend.as_ref()?;
        let path = self.doc.selected()?;
        (path.id == *id && path.is_bend(*index)).then(|| (*index, path.points[*index]))
    }

    pub fn select_bend(&mut self, index: usize) {
        self.bend = self
            .doc
            .selected()
            .filter(|path| path.is_bend(index))
            .map(|path| (path.id.clone(), index));
    }

    pub fn clear_bend(&mut self) -> bool {
        self.bend.take().is_some()
    }

    /// A pan owns only the viewport. In particular, it can continue while
    /// a batch of background image insertions changes the drawing.
    pub fn editing_gesture(&self) -> bool {
        !matches!(self.gesture, None | Some(CanvasGesture::Pan { .. }))
    }

    fn reset_edit_targets(&mut self, keep_crop: bool) {
        if !keep_crop {
            self.crop = None;
        }
        self.clear_bend();
        if self.editing_gesture() {
            self.gesture = None;
        }
    }

    pub fn delete_selection(&mut self) {
        self.act(match self.active_bend() {
            Some((index, _)) => CanvasAction::RemovePoint { index },
            None => CanvasAction::Delete,
        });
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

    /// Pointer gestures belong to one live surface. A tab change can remove
    /// that surface without a release event. Keep any typed text or bent path.
    pub fn finish_gesture_pass(&mut self) -> bool {
        let seen = std::mem::take(&mut self.gesture_seen);
        if seen || self.gesture.is_none() {
            return false;
        }
        self.gesture_surface = None;
        self.gesture = None;
        true
    }

    pub fn can_history(&self, action: CanvasHistoryAction) -> bool {
        if self.conflict.is_some()
            || self.gesture.is_some()
            || self.dialog.is_some()
            || !self.path.is_empty()
        {
            return false;
        }
        match (action, self.history_hint) {
            (CanvasHistoryAction::Restore(n), _) => n <= self.summary.revision.number,
            (CanvasHistoryAction::Redo, Some(CanvasHistoryHint::Edited)) => false,
            (_, Some(_)) => true,
            (_, None) => action.target(&self.summary.revision).is_ok(),
        }
    }

    pub fn history_action(&mut self, action: CanvasHistoryAction) {
        if self.can_history(action) {
            self.special(CanvasChange::History(action));
        }
    }

    /// Drops can reach inactive panes, even while keyboard commands are
    /// suppressed by a dialog. Hover and release must give the same reason.
    pub fn drop_blocker(&self) -> Option<&'static str> {
        if self.conflict.is_some() {
            Some("Resolve the save conflict before dropping here.")
        } else if self.dialog.is_some() {
            Some("Finish the open dialog before dropping here.")
        } else if !self.path.is_empty() {
            Some("Press Enter to finish the path before dropping here.")
        } else if self.gesture.is_some() {
            Some("Finish the current drag before dropping here.")
        } else {
            None
        }
    }

    pub fn ready_for_transfer(&mut self) -> bool {
        if self.conflict.is_some() || self.dialog.is_some() {
            return false;
        }
        if !self.path.is_empty() || self.editing_gesture() {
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
        if change.replaces_document() {
            self.reset_edit_targets(false);
            self.history_hint = Some(match change {
                CanvasChange::History(CanvasHistoryAction::Undo | CanvasHistoryAction::Redo) => {
                    CanvasHistoryHint::Traversing
                }
                _ => CanvasHistoryHint::Edited,
            });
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

    pub fn poll(&mut self, textures: &mut CanvasTextures) {
        if !self.saving {
            return;
        }
        let mut writer = match CanvasWriter::lock(&self.writer) {
            Ok(writer) => writer,
            Err(error) => {
                tracing::error!(drawing = %self.summary.id, ?error, "Canvas save worker stopped");
                self.conflict = Some(format!("{error:#}"));
                self.saving = false;
                self.busy = false;
                return;
            }
        };
        self.saving = writer.active;
        self.busy = writer.exclusive > 0 || self.changes.iter().any(CanvasChange::queued_command);
        if !self.saving && self.changes.is_empty() {
            self.history_hint = None;
        }
        // Polling can precede the next submission, including on close.
        // Preserve previews owned by changes that have not left this editor.
        let here = self
            .changes
            .iter()
            .filter(|change| matches!(change, CanvasChange::Paste(_)))
            .count();
        while self.pastes.len() > writer.pastes + here
            && let Some(preview) = self.pastes.pop_front()
        {
            preview.handoff(textures);
        }
        if self.summary.revision != writer.head.summary.revision {
            self.timeline = CanvasTimeline::default();
        }
        self.summary = writer.head.summary.clone();
        let replaced = writer.replace || writer.recovery.is_some();
        if replaced {
            let view = self.doc.viewport;
            self.doc = writer
                .recovery
                .take()
                .unwrap_or_else(|| writer.head.document.clone());
            self.doc.viewport = view;
            writer.replace = false;
            if self.dialog.is_none() {
                self.focus = true;
            }
        }
        if let Some(conflict) = &writer.conflict {
            self.conflict = Some(conflict.clone());
        }
        let notices = std::mem::take(&mut writer.notices);
        drop(writer);
        if replaced {
            self.find.invalidate();
            self.reset_edit_targets(false);
        }
        if !notices.is_empty() {
            self.unseen_failure = true;
            let messages = self.error.get_or_insert_default();
            for notice in notices {
                if !messages.is_empty() {
                    messages.push('\n');
                }
                messages.push_str(&notice);
            }
        }
        // A completed write already returned the authoritative summary. A
        // size-only update can deliberately keep the old base when a CLI
        // writer won a race. Recheck that case as soon as the editor is idle.
        self.head = if self.saving || self.summary.viewport != self.doc.viewport {
            CanvasRefresh::default()
        } else {
            CanvasRefresh::fresh()
        };
    }
}

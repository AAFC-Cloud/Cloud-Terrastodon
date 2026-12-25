use super::canvas_change::CanvasChange;
use super::canvas_worker::CanvasWorker;
use super::canvas_write_guard::CanvasWriteGuard;
use cloud_terrastodon_command::CancellationErrorExt;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasWriteFailure;
use eframe::egui::ViewportId;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use tokio::runtime::Handle;

/// Serialize edit gestures without waiting for sync_all on the UI thread.
/// The queue survives tab changes and drains under the CT shutdown tracker.
/// The mutex only protects short state transitions, never filesystem work.
pub(super) struct CanvasWriter {
    pub head: CanvasSnapshot,
    queue: VecDeque<CanvasChange>,
    pub active: bool,
    pub replace: bool,
    pub exclusive: usize,
    pub pastes: usize,
    pub conflict: Option<String>,
    pub notices: Vec<String>,
    pub recovery: Option<CanvasDocument>,
}

impl CanvasWriter {
    pub fn new(head: CanvasSnapshot) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            head,
            queue: VecDeque::new(),
            active: false,
            replace: false,
            exclusive: 0,
            pastes: 0,
            conflict: None,
            notices: Vec::new(),
            recovery: None,
        }))
    }

    fn stop(&mut self) {
        self.active = false;
        self.exclusive = 0;
        self.pastes = 0;
        self.queue.clear();
    }

    pub(super) fn interrupt(&mut self, publishing_edit: bool) {
        if publishing_edit
            || self
                .queue
                .iter()
                .any(|c| matches!(c, CanvasChange::Save(..)))
        {
            self.conflict =
                Some("Saving stopped with unpublished edits. Your drawing is still open.".into());
        } else {
            self.notices.push(
                "Saving stopped. Check the drawing before retrying the interrupted action.".into(),
            );
        }
        self.stop();
    }

    pub(super) fn lock(shared: &Mutex<Self>) -> Result<MutexGuard<'_, Self>> {
        shared
            .lock()
            .map_err(|_| eyre!("Canvas writer lock was poisoned by a panic while it was held"))
    }

    pub fn submit(
        shared: &Arc<Mutex<Self>>,
        worker: &CanvasWorker,
        change: CanvasChange,
    ) -> Result<()> {
        let mut writer = Self::lock(shared)?;
        ensure!(
            writer.conflict.is_none(),
            "Resolve the save conflict before making further changes"
        );
        if !change.queued_command() {
            ensure!(
                writer.exclusive == 0 && !writer.replace,
                "Finishing the previous canvas action"
            );
            if matches!(change, CanvasChange::View(_))
                && matches!(writer.queue.back(), Some(CanvasChange::View(_)))
            {
                writer.queue.pop_back();
            }
        } else {
            writer.exclusive += 1;
            writer.pastes += usize::from(matches!(change, CanvasChange::Paste(..)));
        }
        writer.queue.push_back(change);
        if writer.active {
            return Ok(());
        }
        let mut guard = CanvasWriteGuard::begin(shared, &worker.ctx);
        let shared = Arc::clone(shared);
        let store = worker.store.clone();
        let ctx = worker.ctx.clone();
        writer.active = true;
        // Admission can fail synchronously and drop the guard on this thread.
        drop(writer);
        worker.tracker.spawn(
            &worker.scope,
            &Handle::current(),
            "Saving canvas".into(),
            async move |scope| {
                loop {
                    let (base, change) = {
                        let mut state = Self::lock(&shared)?;
                        let Some(change) = state.queue.pop_front() else {
                            state.active = false;
                            guard.complete();
                            drop(state);
                            ctx.request_repaint_of(ViewportId::ROOT);
                            return Ok(());
                        };
                        (state.head.clone(), change)
                    };
                    let command = change.queued_command();
                    let replacing = change.replaces_document();
                    let pasting = matches!(change, CanvasChange::Paste(..));
                    guard.publishing_edit = matches!(change, CanvasChange::Save(..));
                    let result = change.commit(store.clone(), base, &scope).await;
                    if let Err(error) = &result
                        && error.is_cancellation()
                        && scope.is_cancelled()
                    {
                        return result.map(drop);
                    }
                    guard.publishing_edit = false;
                    let mut state = Self::lock(&shared)?;
                    if command {
                        state.exclusive -= 1;
                    }
                    if pasting {
                        state.pastes -= 1;
                    }
                    match result {
                        Ok(snapshot) => {
                            state.head = snapshot;
                            state.replace |= replacing;
                        }
                        // A transfer can fail before there is anything to save.
                        // Continue with the other files in that case. The store
                        // tags failures after the edit is ready for publication.
                        Err(e) if command && e.downcast_ref::<CanvasWriteFailure>().is_none() => {
                            state.notices.push(format!("{e:#}"));
                        }
                        Err(e) => {
                            if replacing {
                                state.recovery = e
                                    .downcast_ref::<CanvasWriteFailure>()
                                    .and_then(CanvasWriteFailure::proposed)
                                    .cloned();
                            }
                            let mut message = format!("{e:#}");
                            let skipped = state.queue.len();
                            if skipped > 0 {
                                let noun = if skipped == 1 {
                                    "operation"
                                } else {
                                    "operations"
                                };
                                message.push_str(&format!(" Stopped {skipped} queued {noun}."));
                            }
                            state.conflict = Some(message);
                            state.stop();
                            guard.complete();
                            drop(state);
                            ctx.request_repaint_of(ViewportId::ROOT);
                            return Ok(());
                        }
                    }
                    drop(state);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            },
        )
    }
}

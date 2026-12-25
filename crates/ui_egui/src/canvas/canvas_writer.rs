use super::canvas_change::CanvasChange;
use super::canvas_worker::CanvasWorker;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasWriteFailure;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;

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

    pub fn submit(
        shared: &Arc<Mutex<Self>>,
        worker: &CanvasWorker,
        change: CanvasChange,
    ) -> Result<()> {
        let mut writer = shared.lock().map_err(|_| eyre!("Canvas writer stopped"))?;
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
        let shared = Arc::clone(shared);
        let store = worker.store.clone();
        let ctx = worker.ctx.clone();
        writer.active = true;
        if let Err(e) = worker.spawn("Saving canvas", async move {
            loop {
                let (base, change) = {
                    let mut state = shared.lock().map_err(|_| eyre!("Canvas writer stopped"))?;
                    let Some(change) = state.queue.pop_front() else {
                        state.active = false;
                        drop(state);
                        ctx.request_repaint();
                        return Ok(());
                    };
                    (state.head.clone(), change)
                };
                let command = change.queued_command();
                let replacing = change.replaces_document();
                let pasting = matches!(change, CanvasChange::Paste(..));
                let result = change.commit(store.clone(), base).await;
                let mut state = shared.lock().map_err(|_| eyre!("Canvas writer stopped"))?;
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
                        state.active = false;
                        state.exclusive = 0;
                        state.pastes = 0;
                        state.queue.clear();
                        drop(state);
                        ctx.request_repaint();
                        return Ok(());
                    }
                }
                drop(state);
                ctx.request_repaint();
            }
        }) {
            writer.active = false;
            writer.exclusive = 0;
            writer.pastes = 0;
            writer.queue.clear();
            return Err(e);
        }
        Ok(())
    }
}

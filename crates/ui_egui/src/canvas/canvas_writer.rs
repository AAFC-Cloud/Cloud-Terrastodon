use super::canvas_change::CanvasChange;
use super::canvas_worker::CanvasWorker;
use crate::background_load;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasStore;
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
    pub conflict: Option<String>,
    pub notice: Option<String>,
}

impl CanvasWriter {
    pub fn new(head: CanvasSnapshot) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            head,
            queue: VecDeque::new(),
            active: false,
            replace: false,
            exclusive: 0,
            conflict: None,
            notice: None,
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
        if let CanvasChange::Save(_, label) = &change {
            ensure!(
                writer.exclusive == 0 && !writer.replace,
                "Finishing the previous canvas action"
            );
            if *label == "View"
                && matches!(writer.queue.back(), Some(CanvasChange::Save(_, "View")))
            {
                writer.queue.pop_back();
            }
        } else {
            writer.exclusive += 1;
        }
        writer.queue.push_back(change);
        if writer.active {
            return Ok(());
        }
        let shared = Arc::clone(shared);
        let store = worker.store.clone();
        let ctx = worker.ctx.clone();
        writer.active = true;
        if let Err(e) = background_load::spawn_read(
            &worker.tracker,
            &worker.scope,
            "Saving canvas",
            move || {
                while let Ok(mut state) = shared.lock() {
                    let Some(change) = state.queue.pop_front() else {
                        state.active = false;
                        drop(state);
                        ctx.request_repaint();
                        break;
                    };
                    let base = state.head.clone();
                    drop(state);
                    let result = Self::perform(&store, &base, &change);
                    let Ok(mut state) = shared.lock() else {
                        break;
                    };
                    let replacing = !matches!(change, CanvasChange::Save(..));
                    if replacing {
                        state.exclusive -= 1;
                    }
                    match result {
                        Ok(snapshot) => {
                            state.head = snapshot;
                            state.replace |= replacing;
                        }
                        Err(e) if replacing => state.notice = Some(format!("{e:#}")),
                        Err(e) => {
                            state.conflict = Some(format!("{e:#}"));
                            state.active = false;
                            state.exclusive = 0;
                            state.queue.clear();
                            drop(state);
                            ctx.request_repaint();
                            break;
                        }
                    }
                    drop(state);
                    ctx.request_repaint();
                }
            },
        ) {
            writer.active = false;
            writer.exclusive = 0;
            writer.queue.clear();
            return Err(e);
        }
        Ok(())
    }

    fn perform(
        store: &CanvasStore,
        base: &CanvasSnapshot,
        change: &CanvasChange,
    ) -> Result<CanvasSnapshot> {
        match change {
            CanvasChange::Save(doc, label) => store.commit(base, doc.clone(), label),
            CanvasChange::History(action) => store.change_history(base, *action),
            _ => {
                let (image, [x, y]) = change
                    .image(&store.assets())?
                    .ok_or_else(|| eyre!("Missing image data"))?;
                image.insert(store, base, Some(x), Some(y), None)
            }
        }
    }
}

use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::NotebookDataChange;
use cloud_terrastodon_shell::NotebookDataCursor;
use cloud_terrastodon_shell::NotebookDataStatus;
use cloud_terrastodon_shell::NotebookEventKind;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookRevision;
use cloud_terrastodon_shell::NotebookSnapshot;
use cloud_terrastodon_shell::NotebookStore;
use eframe::egui::Context;
use eyre::Report;
use eyre::Result;
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;

pub(crate) type Receipt = Result<(NotebookSnapshot, NotebookDataStatus, Option<Report>)>;
type Edit = (
    Option<NotebookEventKind>,
    Vec<NotebookDataChange>,
    mpsc::Sender<Receipt>,
);

/// One ordered writer per live workspace. Only the worker touches the disk.
/// Its cursor tracks writes not yet acknowledged by the UI between frames.
#[derive(Default)]
pub(crate) struct NotebookWriteQueue {
    pending: VecDeque<Edit>,
    cursor: Option<NotebookDataCursor>,
    running: bool,
    // Only the live History view gets these bounded previews. Use the actual
    // committed revision so concurrent writers cannot attach one to another run.
    pub previews: Arc<BTreeMap<NotebookRevision, String>>,
}

impl NotebookWriteQueue {
    pub fn enqueue(
        queue: &Arc<Mutex<Self>>,
        store: &NotebookStore,
        id: NotebookId,
        ctx: &Context,
        observed: Option<&NotebookDataStatus>,
        kind: Option<NotebookEventKind>,
        changes: Vec<NotebookDataChange>,
    ) -> mpsc::Receiver<Receipt> {
        let (tx, rx) = mpsc::channel();
        let mut state = queue.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(status) = observed {
            state.cursor = Some(NotebookDataCursor::new(status.clone()));
        }
        state.pending.push_back((kind, changes, tx));
        if state.running {
            return rx;
        }
        state.running = true;
        drop(state);
        let queue = Arc::clone(queue);
        let ctx = ctx.clone();
        let store = store.clone();
        tokio::task::spawn_blocking(move || {
            loop {
                let ((kind, changes, tx), mut cursor) = {
                    let mut state = queue.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(edit) = state.pending.pop_front() else {
                        state.running = false;
                        return;
                    };
                    (edit, state.cursor.take().unwrap_or_default())
                };
                let write = match kind {
                    Some(mut kind) => {
                        let preview = match &mut kind {
                            NotebookEventKind::CellExecuted { summary, .. } => {
                                summary.preview.take()
                            }
                            _ => None,
                        };
                        store
                            .append_with_values(
                                id,
                                ExecutionOrigin::User,
                                kind,
                                &changes,
                                &mut cursor,
                            )
                            .and_then(|event| {
                                if let Some(text) = preview {
                                    let mut state = queue.lock().unwrap_or_else(|e| e.into_inner());
                                    let previews = Arc::make_mut(&mut state.previews);
                                    previews.insert(event.revision, text);
                                    if previews.len() > 256 {
                                        previews.pop_first();
                                    }
                                }
                                store.snapshot(id, None)
                            })
                    }
                    None => store.save_changes(id, &changes, &mut cursor),
                };
                // Even an unsupported value may accompany a committed execution.
                // Reconcile optimistic controls and history on either outcome.
                let receipt = match write {
                    Ok(snapshot) => Ok((snapshot, cursor.status().clone(), None)),
                    Err(error) => match store.snapshot(id, None) {
                        Ok(snapshot) => {
                            let status = store.data_status(id).unwrap_or_else(|cause| {
                                tracing::warn!(%cause, "Could not reload saved notebook data");
                                cursor.status().clone()
                            });
                            Ok((snapshot, status, Some(error)))
                        }
                        Err(cause) => Err(error.wrap_err(format!(
                            "Could not reload notebook after write failure ({cause:#})"
                        ))),
                    },
                };
                queue.lock().unwrap_or_else(|e| e.into_inner()).cursor = Some(cursor);
                let _ = tx.send(receipt);
                ctx.request_repaint();
            }
        });
        rx
    }
}

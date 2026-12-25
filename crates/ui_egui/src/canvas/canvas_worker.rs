use crate::app::MyApp;
use cloud_terrastodon_command::CancellationErrorExt;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_excalidraw::CanvasStore;
use eframe::egui::Context;
use eframe::egui::ViewportId;
use eyre::Result;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use tokio::runtime::Handle;

/// Captures the active profile for a single job. Disk mutations participate
/// in the app's normal deferred-cancellation and shutdown accounting.
#[derive(Clone)]
pub(super) struct CanvasWorker {
    pub ctx: Context,
    pub store: CanvasStore,
    pub tracker: AppWorkTracker,
    pub scope: CancellationScope,
}

impl CanvasWorker {
    pub fn new(app: &MyApp, ctx: &Context) -> Self {
        Self {
            ctx: ctx.clone(),
            store: app.canvases.store.clone(),
            tracker: app.work_tracker.clone(),
            scope: app.executor.cancellation().clone(),
        }
    }

    pub fn launch<T: Send + 'static>(
        &self,
        label: &'static str,
        task: impl FnOnce(&CanvasStore, &CancellationScope) -> Result<T> + Send + 'static,
    ) -> Result<Receiver<Result<T>>> {
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = self.ctx.clone();
        let store = self.store.clone();
        self.tracker.spawn(
            &self.scope,
            &Handle::current(),
            label.into(),
            async move |child| {
                let span = tracing::Span::current();
                // App work can cancel this individual job. Keep the sender
                // with the blocking task so an admitted write can still
                // report its result even as the wrapper is shutting down.
                let operation = child.clone();
                let handle = tokio::task::spawn_blocking(move || {
                    span.in_scope(|| {
                        let result = operation.with_scope(|job| task(&store, &job));
                        let cancellation = result
                            .as_ref()
                            .err()
                            .and_then(CancellationErrorExt::as_cancellation)
                            .cloned();
                        let delivery = tx.send(result);
                        ctx.request_repaint_of(ViewportId::ROOT);
                        // File errors delivered to a live editor are handled
                        // there. An undelivered failure belongs to the tracker.
                        if let Err(undelivered) = delivery {
                            if let Err(error) = &undelivered.0 {
                                tracing::warn!(%label, ?error, "Canvas job lost its receiver");
                            }
                            return undelivered.0.map(drop);
                        }
                        if let Some(reason) = cancellation {
                            return Err(reason.into());
                        }
                        Ok(())
                    })
                });
                // A blocking thread cannot be aborted by dropping its handle.
                // Protect only the join. The task still sees cancellation on
                // its original child and can stop before publication.
                child
                    .finish_required("Joining the canvas worker", async move |_| handle.await?)
                    .await
            },
        )?;
        Ok(rx)
    }
}

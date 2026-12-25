use crate::app::MyApp;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_excalidraw::CanvasStore;
use eframe::egui::Context;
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

    pub fn spawn(
        &self,
        label: &'static str,
        work: impl Future<Output = Result<()>> + Send + 'static,
    ) -> Result<()> {
        self.tracker.spawn(
            &self.scope,
            &Handle::current(),
            label.into(),
            async move |child| child.deferred(label, async move |_| work.await).await,
        )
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
                tokio::task::spawn_blocking(move || {
                    span.in_scope(|| {
                        let result = child.with_scope(|job| task(&store, &job));
                        let _ = tx.send(result);
                        ctx.request_repaint();
                    })
                })
                .await?;
                Ok(())
            },
        )?;
        Ok(rx)
    }
}

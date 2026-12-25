use crate::background_load;
use cloud_terrastodon_excalidraw::CanvasStore;
use eframe::egui::Context;
use eyre::Result;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use std::time::Instant;

/// Read one visible resource on a timer. A drawing never requires a scan of
/// the library or the configured discovery folders. Dropping a slot discards
/// any outstanding result, including reads that predate a write.
pub(super) struct CanvasRefresh<T> {
    pending: Option<Receiver<Result<T>>>,
    next: Option<Instant>,
    pub error: Option<String>,
}

impl<T> Default for CanvasRefresh<T> {
    fn default() -> Self {
        Self {
            pending: None,
            next: None,
            error: None,
        }
    }
}

impl<T: Send + 'static> CanvasRefresh<T> {
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn schedule(
        &mut self,
        ctx: &Context,
        store: &CanvasStore,
        read: impl FnOnce(&CanvasStore) -> Result<T> + Send + 'static,
    ) {
        if self.pending() {
            return;
        }
        let now = Instant::now();
        if let Some(next) = self.next
            && next > now
        {
            ctx.request_repaint_after(next - now);
            return;
        }
        let store = store.clone();
        self.pending = Some(background_load::launch_context(ctx, move || read(&store)));
    }

    pub fn receive(&mut self) -> Option<T> {
        let result = background_load::receive(&mut self.pending)?;
        self.next = Some(Instant::now() + Duration::from_secs(3));
        match result {
            Ok(value) => {
                self.error = None;
                Some(value)
            }
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                None
            }
        }
    }
}

use super::canvas_writer::CanvasWriter;
use eframe::egui::Context;
use std::sync::Arc;
use std::sync::Mutex;

/// Own the queue before the tracker polls its task. If admission is cancelled
/// the factory never runs, but the editor still needs to release the queue.
pub(super) struct CanvasWriteGuard {
    writer: Option<Arc<Mutex<CanvasWriter>>>,
    ctx: Context,
    pub publishing_edit: bool,
}

impl CanvasWriteGuard {
    pub fn begin(writer: &Arc<Mutex<CanvasWriter>>, ctx: &Context) -> Self {
        Self {
            writer: Some(Arc::clone(writer)),
            ctx: ctx.clone(),
            publishing_edit: false,
        }
    }

    /// Call with the queue locked, before a new writer can take ownership.
    pub fn complete(&mut self) {
        self.writer = None;
    }
}

impl Drop for CanvasWriteGuard {
    fn drop(&mut self) {
        let Some(shared) = self.writer.take() else {
            return;
        };
        match shared.lock() {
            Ok(mut writer) => writer.interrupt(self.publishing_edit),
            Err(_) => tracing::error!("Canvas writer lock was poisoned during cleanup"),
        }
        self.ctx.request_repaint();
    }
}

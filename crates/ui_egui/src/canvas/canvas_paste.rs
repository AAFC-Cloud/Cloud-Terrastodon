use super::canvas_change::CanvasChange;
use super::canvas_editor::CanvasEditor;
use super::canvas_image_source::CanvasImageSource;
use super::canvas_painter::CanvasPainter;
use super::canvas_paste_preview::CanvasPastePreview;
use super::canvas_system_clipboard::CanvasSystemClipboard;
use super::canvas_textures::CanvasTextures;
use super::canvas_worker::CanvasWorker;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::ViewportId;
use eyre::Result;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::sync::watch;

/// A live preview is independent of the durable undo stack. Once its change
/// commits, the regular texture cache can take ownership without a flash.
pub(super) struct CanvasPaste {
    received: mpsc::Receiver<CanvasPastePreview>,
    preview: Option<CanvasPastePreview>,
    digest: Arc<OnceLock<CanvasAssetDigest>>,
    next: watch::Sender<()>,
}

impl CanvasPaste {
    #[cfg(test)]
    pub fn preview_size(&self) -> Option<[usize; 2]> {
        Some(self.preview.as_ref()?.texture.as_ref()?.size())
    }

    pub fn paint(&mut self, surface: &CanvasPainter, textures: &mut CanvasTextures) {
        if self.preview.is_none() {
            self.preview = self.received.try_recv().ok();
        }
        if let Some(preview) = &mut self.preview {
            preview.paint(surface, textures);
        }
    }

    pub fn handoff(self, textures: &mut CanvasTextures) {
        if let Some(texture) = self.preview.and_then(|preview| preview.texture)
            && let Some(key) = self.digest.get()
        {
            textures.accept_preview(key, texture);
        }
    }
}

impl CanvasEditor {
    fn ready_to_publish(&mut self) -> bool {
        if self.conflict.is_some() {
            return false;
        }
        if self.busy {
            self.error =
                Some("Wait for the pending edit to finish, then copy or cut again.".into());
            return false;
        }
        true
    }

    pub(super) fn ready_to_copy(&mut self) -> bool {
        !self.doc.selection.is_empty() && self.ready_to_publish()
    }

    pub fn copy_image(&mut self) {
        if self.doc.drawing().elements.is_empty() || !self.ready_to_publish() {
            return;
        }
        let clipboard = CanvasSystemClipboard::current();
        self.special(CanvasChange::CopyImage(Box::new(move |pixels| {
            clipboard.write_image(pixels)
        })));
    }

    pub fn copy_selection(&mut self, cut: bool) {
        if !self.ready_to_copy() {
            return;
        }
        let clipboard = CanvasSystemClipboard::current();
        self.special(CanvasChange::CopySelection {
            cut,
            deliver: Box::new(move |text| clipboard.write(text)),
        });
    }

    pub fn paste(&mut self, worker: &CanvasWorker, at: [f64; 2]) {
        let clipboard = CanvasSystemClipboard::current();
        self.paste_from(worker, at, move || {
            clipboard
                .image(false)?
                .ok_or_else(|| eyre::eyre!("Copy an image first"))
        });
    }

    pub(super) fn paste_shortcut(&mut self, worker: &CanvasWorker, at: [f64; 2]) {
        let Some(clipboard) = CanvasSystemClipboard::unmatched_release() else {
            return;
        };
        self.prepare_image(
            worker,
            self.doc.viewport,
            at,
            CanvasImageSource::Clipboard(Box::new(move || clipboard.image(true))),
        );
    }

    pub(super) fn paste_from(
        &mut self,
        worker: &CanvasWorker,
        at: [f64; 2],
        capture: impl FnOnce() -> Result<CanvasRaster> + Send + 'static,
    ) {
        self.prepare_image(
            worker,
            self.doc.viewport,
            at,
            CanvasImageSource::Clipboard(Box::new(move || capture().map(Some))),
        );
    }

    /// Fit a batch in a grid near the drop point. Each image retains its
    /// native aspect and is independently undoable, in the original order.
    pub fn image_files(
        &mut self,
        worker: &CanvasWorker,
        view: CanvasViewport,
        at: [f64; 2],
        paths: Vec<PathBuf>,
    ) {
        if paths.is_empty() {
            return;
        }
        let cols = (paths.len() as f64).sqrt().ceil() as usize;
        let rows = paths.len().div_ceil(cols);
        let mut cell = view;
        cell.size = [view.size[0] / cols as f64, view.size[1] / rows as f64];
        let center = view.screen(at);
        let batch = paths.len() > 1;
        for (i, path) in paths.into_iter().enumerate() {
            let at = if batch {
                let indices = [i % cols, i / cols];
                let point = std::array::from_fn(|axis| {
                    let size = view.size[axis];
                    // Keep the outer image edges inside the editor even
                    // when the drag ends near an edge of a split pane.
                    let offset = (center[axis] - size * 0.5).clamp(-size * 0.08, size * 0.08);
                    offset + size * 0.08 + (indices[axis] as f64 + 0.5) * cell.size[axis] * 0.84
                });
                view.world(point)
            } else {
                at
            };
            self.prepare_image(worker, cell, at, CanvasImageSource::File(path));
        }
    }

    pub(super) fn observe_paste_scale(&self, view: CanvasViewport, pixels_per_point: f32) {
        let scale = view.zoom * f64::from(pixels_per_point);
        // The value is only a hint. It does not publish any other data.
        self.paste_scale.store(scale.to_bits(), Ordering::Relaxed);
    }

    fn prepare_image(
        &mut self,
        worker: &CanvasWorker,
        view: CanvasViewport,
        at: [f64; 2],
        source: CanvasImageSource,
    ) {
        if !self.ready_for_transfer() {
            return;
        }
        let assets = worker.store.assets();
        let ctx = worker.ctx.clone();
        self.observe_paste_scale(view, ctx.pixels_per_point());
        let latest_scale = Arc::clone(&self.paste_scale);
        let (preview, received) = mpsc::sync_channel(1);
        let (complete, result) = oneshot::channel();
        let digest = Arc::new(OnceLock::new());
        let key = Arc::clone(&digest);
        // Tokio may start later tasks first. Admit this drawing's requests
        // in gesture order, then let the image workers proceed concurrently.
        // Leave the previous gate intact if the tracker rejects admission.
        let previous = self.pastes.back().map(|paste| paste.next.clone());
        let (next, gate) = watch::channel(());
        const LABEL: &str = "Preparing canvas image";
        let task = async move |scope| {
            if let Some(previous) = previous {
                previous.closed().await;
            }
            let mut gate = Some(gate);
            let output = source
                .prepare(
                    &scope,
                    || {
                        // Wake the next request on the first capture or
                        // encoder slot. Cancellation also drops this gate.
                        drop(gate.take());
                        !complete.is_closed()
                    },
                    move |raw| {
                        let bounds = CanvasImage::placement(raw.size(), view, at, None)?;
                        let scale = f64::from_bits(latest_scale.load(Ordering::Relaxed));
                        if let Some(sample) = CanvasPastePreview::prepare(bounds, scale, &raw)
                            && preview.send(sample).is_ok()
                        {
                            ctx.request_repaint_of(ViewportId::ROOT);
                        }
                        let image = raw.save(&assets)?;
                        let _ = key.set(*image.digest());
                        Ok((image, bounds))
                    },
                )
                .await;
            CanvasWorker::deliver(LABEL, output, |value| complete.send(value))
        };
        if let Err(error) =
            worker
                .tracker
                .spawn(&worker.scope, &Handle::current(), LABEL.into(), task)
        {
            self.unseen_failure = true;
            self.error = Some(format!("{error:#}"));
            return;
        }
        self.pastes.push_back(CanvasPaste {
            received,
            preview: None,
            digest,
            next,
        });
        self.special(CanvasChange::Paste(result));
    }
}

use super::canvas_change::CanvasChange;
use super::canvas_editor::CanvasEditor;
use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_textures::CanvasTextures;
use super::canvas_worker::CanvasWorker;
use arboard::Clipboard;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasImageInput;
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Color32;
use eframe::egui::ColorImage;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextureHandle;
use eframe::egui::TextureOptions;
use eframe::egui::pos2;
use eyre::Context;
use eyre::Result;
use eyre::eyre;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::mpsc;
use tokio::sync::Semaphore;
use tokio::sync::oneshot;

/// Keep PNG encoders off the save queue. Three 4K RGBA inputs total about
/// 95 MiB. Additional requests wait without allocating decoded pixels.
static ENCODERS: Semaphore = Semaphore::const_new(3);
static CLIPBOARD: Mutex<()> = Mutex::new(());

/// A live preview is independent of the durable undo stack. Once its change
/// commits, the regular texture cache can take ownership without a flash.
pub(super) struct CanvasPaste {
    received: mpsc::Receiver<(CanvasRect, ColorImage)>,
    preview: Option<(CanvasRect, TextureHandle)>,
    digest: Arc<OnceLock<CanvasAssetDigest>>,
}

impl CanvasPaste {
    #[cfg(test)]
    pub fn visible(&self) -> bool {
        self.preview.is_some()
    }

    pub fn paint(&mut self, surface: &CanvasPainter) {
        if self.preview.is_none()
            && let Ok((bounds, pixels)) = self.received.try_recv()
        {
            let texture =
                surface
                    .paint
                    .ctx()
                    .load_texture("canvas-paste", pixels, TextureOptions::LINEAR);
            self.preview = Some((bounds, texture));
        }
        if let Some((bounds, texture)) = &self.preview {
            let area = surface.rect(*bounds);
            surface.paint.image(
                texture.id(),
                area,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            surface
                .paint
                .rect_stroke(area, 2, Stroke::new(1., ACCENT), StrokeKind::Outside);
        }
    }

    pub fn handoff(self, textures: &mut CanvasTextures) {
        if let Some((_, texture)) = self.preview
            && let Some(key) = self.digest.get()
        {
            textures.accept_preview(key, texture);
        }
    }
}

impl CanvasEditor {
    pub fn copy_selection(&mut self, cut: bool) {
        if self.busy || self.conflict.is_some() || self.doc.selection.is_empty() {
            return;
        }
        #[cfg(windows)]
        let expected = clipboard_win::seq_num();
        self.special(CanvasChange::CopySelection {
            cut,
            deliver: Box::new(move |text| {
                let _lock = CLIPBOARD
                    .lock()
                    .map_err(|_| eyre!("Clipboard write interrupted"))?;
                #[cfg(windows)]
                eyre::ensure!(
                    expected == clipboard_win::seq_num(),
                    "Clipboard changed while preparing the selection. Copy again."
                );
                Clipboard::new()
                    .wrap_err("Opening the clipboard")?
                    .set_text(text)
                    .wrap_err("Copying the selection")
            }),
        });
    }

    pub fn paste(&mut self, worker: &CanvasWorker, at: [f64; 2]) {
        #[cfg(windows)]
        let expected = clipboard_win::seq_num();
        self.paste_from(worker, at, move || {
            // A scheduled worker can start after a second copy command.
            // Never substitute a later screenshot for the requested one.
            let _lock = CLIPBOARD
                .lock()
                .map_err(|_| eyre!("Clipboard read interrupted"))?;
            #[cfg(windows)]
            let check = || -> Result<()> {
                eyre::ensure!(
                    expected.is_some() && expected == clipboard_win::seq_num(),
                    "Clipboard changed before capture. Copy the intended image and paste again."
                );
                Ok(())
            };
            #[cfg(windows)]
            check()?;
            let data = Clipboard::new()
                .wrap_err("Opening the clipboard")?
                .get_image()
                .wrap_err("Copy an image first or insert it from a file")?;
            #[cfg(windows)]
            check()?;
            CanvasRaster::from_rgba(
                data.width.try_into()?,
                data.height.try_into()?,
                data.bytes.into_owned(),
            )
        });
    }

    pub(super) fn paste_from(
        &mut self,
        worker: &CanvasWorker,
        at: [f64; 2],
        capture: impl FnOnce() -> Result<CanvasRaster> + Send + 'static,
    ) {
        self.prepare_image(worker, self.doc.viewport, at, move || {
            capture().map(CanvasImageInput::from)
        });
    }

    /// Fit a batch in a grid near the drop point. Each image retains its
    /// native aspect and is independently undoable, in the original order.
    pub fn image_files(&mut self, worker: &CanvasWorker, at: [f64; 2], paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let view = self.doc.viewport;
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
            self.prepare_image(worker, cell, at, move || CanvasImageInput::read(&path));
        }
    }

    fn prepare_image(
        &mut self,
        worker: &CanvasWorker,
        view: CanvasViewport,
        at: [f64; 2],
        capture: impl FnOnce() -> Result<CanvasImageInput> + Send + 'static,
    ) {
        if !self.ready_for_transfer() {
            return;
        }
        let assets = worker.store.assets();
        let ctx = worker.ctx.clone();
        let (preview, received) = mpsc::sync_channel(1);
        let (complete, result) = oneshot::channel();
        let digest = Arc::new(OnceLock::new());
        let key = Arc::clone(&digest);
        let task = async move {
            let slot = ENCODERS.acquire().await?;
            if complete.is_closed() {
                return Ok(());
            }
            let output = tokio::task::spawn_blocking(move || {
                let raw = capture()?;
                let bounds = CanvasImage::placement(raw.size(), view, at, None)?;
                let image = raw.save_with_preview(&assets, |pixels| {
                    let color = ColorImage::from_rgba_unmultiplied(
                        pixels.size().map(|n| n as usize),
                        pixels.bytes(),
                    );
                    if preview.send((bounds, color)).is_ok() {
                        ctx.request_repaint();
                    }
                })?;
                let _ = key.set(*image.digest());
                eyre::Ok((image, bounds))
            })
            .await
            .map_err(eyre::Report::from)
            .and_then(|r| r);
            drop(slot);
            let _ = complete.send(output);
            Ok(())
        };
        if let Err(error) = worker.spawn("Preparing canvas image", task) {
            self.error = Some(format!("{error:#}"));
            return;
        }
        self.pastes.push_back(CanvasPaste {
            received,
            preview: None,
            digest,
        });
        self.special(CanvasChange::Paste(result));
    }
}

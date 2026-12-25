use super::canvas_texture::CanvasTexture;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasAssets;
use eframe::egui::Context;
use eyre::Result;
use eyre::eyre;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use tokio::sync::Semaphore;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

/// Each permit covers the source bytes, decode, resize and pixel conversion.
/// Queued previews wait asynchronously without occupying a blocking thread.
static IMAGE_READERS: Semaphore = Semaphore::const_new(CanvasTextureRequest::PARALLEL);

pub(super) struct CanvasTextureRequest {
    pub side: u32,
    pub seen: u64,
    result: oneshot::Receiver<Result<CanvasTexture>>,
    pub staged: Option<CanvasTexture>,
}

impl CanvasTextureRequest {
    pub const PARALLEL: usize = 3;

    pub fn start(
        ctx: &Context,
        assets: &CanvasAssets,
        digest: &CanvasAssetDigest,
        side: u32,
        svg: bool,
        first: bool,
        source_decodes: Arc<AtomicU64>,
    ) -> Self {
        let (send, result) = oneshot::channel();
        let source = assets.clone();
        let key = *digest;
        let seen = ctx.cumulative_pass_nr();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let Ok(permit) = IMAGE_READERS.acquire().await else {
                return;
            };
            // The drawing may have scrolled out of view or been closed.
            if send.is_closed() {
                return;
            }
            let read = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let level = if first {
                    source.first_raster(&key, svg, side)
                } else {
                    source.raster(&key, svg, side)
                }?;
                if level.decoded_source {
                    source_decodes.fetch_add(1, Ordering::Relaxed);
                }
                Ok(CanvasTexture::from(level))
            })
            .await
            .unwrap_or_else(|e| Err(eyre!("Image worker stopped: {e}")));
            if send.send(read).is_ok() {
                ctx.request_repaint();
            }
        });
        Self {
            side,
            seen,
            result,
            staged: None,
        }
    }

    pub fn staged_bytes(&self) -> usize {
        self.staged
            .as_ref()
            .map_or(0, |texture| texture.resident.bytes)
    }

    pub fn poll(&mut self) -> Option<Result<CanvasTexture>> {
        if let Some(staged) = self.staged.take() {
            return Some(Ok(staged));
        }
        match self.result.try_recv() {
            Ok(pixels) => Some(pixels),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Closed) => Some(Err(eyre!("Image worker stopped"))),
        }
    }

    /// Conservative RGBA footprint before the aspect ratio is known.
    /// Account for work queue overhead on very small thumbnail requests.
    pub fn reservation(side: u32) -> usize {
        (side.max(128) as usize).pow(2) * 4
    }
}

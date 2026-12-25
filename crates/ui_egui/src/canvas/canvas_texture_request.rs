use super::canvas_texture::CanvasTexture;
use super::canvas_texture_target::CanvasTextureTarget;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasRaster;
use eframe::egui::Context;
use eframe::egui::ViewportId;
use eyre::Result;
use eyre::eyre;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use tokio::sync::Semaphore;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

/// Each permit covers the source bytes, decode, resize and pixel conversion.
/// Queued previews wait asynchronously without occupying a blocking thread.
static IMAGE_READERS: Semaphore = Semaphore::const_new(CanvasTextureRequest::PARALLEL);

// Eight workers filled the cold 64-image view in 5.3s instead of 12.1s.
// Keep the three unrestricted workers. On larger machines use up to five
// extra slots for one 4K RGBA buffer and its compressed PNG per slot.
const PREVIEW_SOURCE_BYTES: usize = 40 * 1024 * 1024;
const EXTRA_SOURCE_BUDGET: usize = 200 * 1024 * 1024;
static EXTRA_PREVIEWS: LazyLock<Semaphore> = LazyLock::new(|| {
    let processors = thread::available_parallelism().map_or(1, |n| n.get());
    let extra = (processors / 4).saturating_sub(CanvasTextureRequest::PARALLEL);
    Semaphore::new(extra.min(EXTRA_SOURCE_BUDGET / PREVIEW_SOURCE_BYTES))
});

pub(super) struct CanvasTextureRequest {
    pub side: u32,
    pub target: CanvasTextureTarget,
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
        target: CanvasTextureTarget,
        source_decodes: Arc<AtomicU64>,
    ) -> Self {
        let (mut send, result) = oneshot::channel();
        let source = assets.clone();
        let key = *digest;
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let first = target == CanvasTextureTarget::FirstPaint;
            let mut small = first && !svg && side <= CanvasRaster::PREVIEW_SIDE;
            let read = loop {
                let (permit, limited) = tokio::select! {
                    biased;
                    _ = send.closed() => return,
                    permit = IMAGE_READERS.acquire() => (permit, false),
                    permit = EXTRA_PREVIEWS.acquire(), if small => (permit, true),
                };
                let Ok(permit) = permit else { return };
                let source = source.clone();
                let decodes = Arc::clone(&source_decodes);
                let attempt = tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let level = if limited {
                        let Some(level) =
                            source.preview_with_budget(&key, side, PREVIEW_SOURCE_BYTES)?
                        else {
                            return Ok(None);
                        };
                        level
                    } else if first {
                        source.first_raster(&key, svg, side)?
                    } else {
                        source.raster(&key, svg, side)?
                    };
                    if level.decoded_source {
                        decodes.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(Some(CanvasTexture::from(level)))
                })
                .await
                .unwrap_or_else(|e| Err(eyre!("Image worker stopped: {e}")));
                match attempt {
                    Ok(Some(texture)) => break Ok(texture),
                    Err(error) => break Err(error),
                    // Unrecognized format or larger than one preview slot.
                    // Wait for a regular worker without holding a permit.
                    Ok(None) => small = false,
                }
            };
            if send.send(read).is_ok() {
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
        Self {
            side,
            result,
            target,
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

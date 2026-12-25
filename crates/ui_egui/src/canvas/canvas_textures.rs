use super::canvas_motion::CanvasMotion;
use super::canvas_painter::CanvasPainter;
use super::canvas_texture::CanvasTexture;
use super::canvas_texture_request::CanvasTextureRequest;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::TextureHandle;
use eframe::egui::TextureId;
use eframe::egui::TextureOptions;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::time::Duration;

type Resident = (u32, u64, TextureHandle);

/// One shared texture per distinct source across tabs and Overview. At most
/// three workers decode images, with a frame of read-ahead for small mips.
/// All file reads, downsampling and color conversion run on blocking workers.
#[derive(Default)]
pub(super) struct CanvasTextures {
    loaded: HashMap<CanvasAssetDigest, Resident>,
    pending: HashMap<CanvasAssetDigest, CanvasTextureRequest>,
    motion: HashMap<Id, CanvasMotion>,
    deferred: bool,
    failed: HashMap<CanvasAssetDigest, String>,
    pub bytes: usize,
    pub uploads: u64,
    pub requests: u64,
    pub source_decodes: u64,
    tick: u64,
    upload_bytes: usize,
}

impl CanvasTextures {
    pub const BUDGET: usize = 128 * 1024 * 1024;

    const PER_FRAME: usize = 8 * 1024 * 1024;

    pub fn get(&self, digest: &CanvasAssetDigest) -> Option<TextureId> {
        self.loaded.get(digest).map(|entry| entry.2.id())
    }
    pub fn error(&self, digest: &CanvasAssetDigest) -> Option<&str> {
        self.failed.get(digest).map(String::as_str)
    }
    pub fn retry(&mut self) {
        self.failed.clear();
    }

    /// Bound the total requested pixels as a group. Without this a dense
    /// view can evict the first visible screenshot while loading the last.
    fn plan(
        doc: &CanvasDocument,
        view: CanvasViewport,
        ppp: f32,
        max_side: usize,
    ) -> BTreeMap<&CanvasAssetDigest, (u32, bool)> {
        let mut plan = BTreeMap::<&CanvasAssetDigest, (u32, bool)>::new();
        let visible = view.bounds();
        let ceiling = 1u32 << max_side.clamp(1, 4096).ilog2();
        for item in &doc.drawing().elements {
            let Some(file) = item.file_id.as_deref() else {
                continue;
            };
            if !item.visible_bounds().intersects(visible) {
                continue;
            }
            let Some(asset) = doc.scene().asset(file) else {
                continue;
            };
            let Some(key) = asset.digest() else {
                continue;
            };
            let source = item.image_source_bounds();
            let pixels = source.width.max(source.height) * view.zoom * f64::from(ppp);
            let side = (pixels.ceil().max(1.) as u32)
                .min(ceiling)
                .next_power_of_two();
            let size = plan.entry(key).or_insert((side, asset.is_svg()));
            size.0 = size.0.max(side);
        }
        loop {
            let bytes = plan
                .values()
                .map(|(n, _)| u64::from(*n) * u64::from(*n) * 4)
                .sum::<u64>();
            if bytes <= Self::BUDGET as u64 {
                break;
            }
            let Some(largest) = plan.values().map(|v| v.0).max().filter(|n| *n > 1) else {
                break;
            };
            for (side, _) in plan.values_mut() {
                if *side == largest {
                    *side /= 2;
                }
            }
        }
        plan
    }

    pub fn prepare(
        &mut self,
        surface: &CanvasPainter,
        assets: &CanvasAssets,
        doc: &CanvasDocument,
    ) {
        let ctx = surface.paint.ctx();
        let tick = ctx.cumulative_pass_nr();
        if self.tick != tick {
            // Wait a complete layout pass before discarding an unseen job.
            // Another pane can still be using the same source in this frame.
            self.pending.retain(|_, job| job.seen == self.tick);
            self.motion.retain(|_, camera| camera.seen == self.tick);
            self.tick = tick;
            self.upload_bytes = 0;
            self.deferred = false;
        }
        let delay = CanvasMotion::delay(&mut self.motion, surface);
        let plan = Self::plan(
            doc,
            surface.view,
            ctx.pixels_per_point(),
            ctx.input(|i| i.max_texture_side),
        );
        for (&key, &(side, _)) in &plan {
            let mut covered = false;
            if let Some(entry) = self.loaded.get_mut(key) {
                entry.1 = tick;
                covered = entry.0 >= side;
            }
            if let Some(job) = self.pending.get_mut(key)
                && (!covered || job.side <= side)
            {
                job.seen = tick;
            }
        }
        self.receive(ctx);
        let mut reserved: usize = self
            .pending
            .values()
            .map(|job| CanvasTextureRequest::reservation(job.side))
            .sum();
        // Fill gaps first. A frame of small mips can be read ahead, but
        // full-resolution requests cannot flood the worker or upload queue.
        for first in [true, false] {
            for (&key, &(side, svg)) in &plan {
                if self.loaded.get(key).is_some_and(|entry| entry.0 != 0) == first
                    || self.failed.contains_key(key)
                    || self.pending.contains_key(key)
                {
                    continue;
                }
                if let Some((loaded, _, texture)) = self.loaded.get(key) {
                    if *loaded >= side
                        && (*loaded == side
                            || self.bytes < Self::BUDGET * 3 / 4
                            || texture.size().iter().all(|&n| n <= side as usize))
                    {
                        continue;
                    }
                    if *loaded != 0 && *loaded < side && !delay.is_zero() {
                        self.deferred = true;
                        ctx.request_repaint_after(delay);
                        continue;
                    }
                }
                let cost = CanvasTextureRequest::reservation(side);
                if self.pending.len() >= CanvasTextureRequest::PARALLEL
                    && reserved + cost > Self::PER_FRAME
                {
                    continue;
                }
                reserved += cost;
                self.requests += 1;
                let job = CanvasTextureRequest::start(ctx, assets, key, side, svg, first);
                self.pending.insert(*key, job);
            }
        }
    }

    #[cfg(test)]
    pub fn settled(&self) -> bool {
        self.pending.is_empty() && !self.deferred
    }

    fn receive(&mut self, ctx: &Context) {
        let mut ready = Vec::new();
        self.pending.retain(|key, job| {
            if job.seen != self.tick {
                // One more pass drops obsolete results without a GPU upload.
                ctx.request_repaint_after(Duration::from_millis(24));
                return true;
            }
            if self.upload_bytes >= Self::PER_FRAME {
                ctx.request_repaint();
                return true;
            }
            let Some(result) = job.poll() else {
                return true;
            };
            if let Ok(texture) = &result {
                self.upload_bytes += texture.pixels.pixels.len() * 4;
            }
            ready.push((*key, result));
            false
        });
        for (key, result) in ready {
            let CanvasTexture {
                pixels,
                side,
                decoded,
            } = match result {
                Ok(pixels) => pixels,
                Err(e) => {
                    if self.failed.len() >= 512 {
                        self.failed.clear();
                    }
                    self.failed.insert(key, format!("{e:#}"));
                    continue;
                }
            };
            self.source_decodes += u64::from(decoded);
            let handle = ctx.load_texture(
                format!("canvas-{key}-{side}"),
                pixels,
                TextureOptions::LINEAR,
            );
            self.uploads += 1;
            self.retain_texture(key, side, handle);
        }
    }

    pub fn accept_preview(&mut self, key: &CanvasAssetDigest, texture: TextureHandle) {
        // Zero marks the sampled paste preview. Keep it visible until a
        // normal, filtered level is available, even if the camera is moving.
        if !self.loaded.contains_key(key) {
            self.retain_texture(*key, 0, texture);
        }
    }

    fn retain_texture(&mut self, key: CanvasAssetDigest, side: u32, handle: TextureHandle) {
        let required = handle.byte_size();
        if let Some((_, _, texture)) = self.loaded.remove(&key) {
            self.bytes -= texture.byte_size();
        }
        while self.bytes + required > Self::BUDGET {
            let Some(oldest) = self
                .loaded
                .iter()
                .min_by_key(|(_, (_, when, texture))| {
                    (*when, std::cmp::Reverse(texture.byte_size()))
                })
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((_, _, texture)) = self.loaded.remove(&oldest) {
                self.bytes -= texture.byte_size();
            }
        }
        self.bytes += required;
        self.loaded.insert(key, (side, self.tick, handle));
    }
}

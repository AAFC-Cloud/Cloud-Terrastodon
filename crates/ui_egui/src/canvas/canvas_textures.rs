use super::canvas_motion::CanvasMotion;
use super::canvas_painter::CanvasPainter;
use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use super::canvas_texture_request::CanvasTextureRequest;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::ColorImage;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::TextureHandle;
#[cfg(test)]
use eframe::egui::TextureId;
use eframe::egui::TextureOptions;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

/// One shared image level per distinct source across tabs and Overview. At most
/// three workers decode images, with a frame of read-ahead for small mips.
/// All file reads, downsampling and color conversion run on blocking workers.
#[derive(Default)]
pub(super) struct CanvasTextures {
    loaded: HashMap<CanvasAssetDigest, CanvasResident>,
    pending: HashMap<CanvasAssetDigest, CanvasTextureRequest>,
    motion: HashMap<Id, CanvasMotion>,
    deferred: bool,
    failed: HashMap<CanvasAssetDigest, (u64, String)>,
    pub bytes: usize,
    pub uploads: u64,
    pub requests: u64,
    // Count successful source decodes on the worker, even when a change
    // of viewport cancels a result before it reaches the GPU.
    source_decodes: Arc<AtomicU64>,
    tick: u64,
    frame: u64,
    upload_bytes: usize,
}

impl CanvasTextures {
    pub const BUDGET: usize = 128 * 1024 * 1024;

    pub const PER_FRAME: usize = 8 * 1024 * 1024;

    #[cfg(test)]
    pub fn source_decodes(&self) -> u64 {
        self.source_decodes
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn resident(&self, digest: &CanvasAssetDigest) -> Option<&CanvasResident> {
        self.loaded.get(digest)
    }

    #[cfg(test)]
    pub fn get(&self, digest: &CanvasAssetDigest) -> Option<TextureId> {
        self.resident(digest)?
            .handles
            .first()
            .map(TextureHandle::id)
    }

    pub fn error(&self, digest: &CanvasAssetDigest) -> Option<&str> {
        self.failed.get(digest).map(|(_, message)| message.as_str())
    }
    pub fn retry(&mut self) {
        self.failed.clear();
    }

    /// Request pixels only for the visible crop at the physical screen scale.
    fn plan(
        doc: &CanvasDocument,
        view: CanvasViewport,
        ppp: f32,
        max_side: usize,
    ) -> BTreeMap<&CanvasAssetDigest, (u32, bool)> {
        let mut plan = BTreeMap::<&CanvasAssetDigest, (u32, bool)>::new();
        let visible = view.bounds();
        let max_square = (Self::BUDGET / 4).isqrt();
        let ceiling = 1u32 << max_side.clamp(1, max_square).ilog2();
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
        plan
    }

    /// Multiple visible panes must agree on a single useful level per asset.
    /// Otherwise a thumbnail can repeatedly replace an editor's detailed
    /// texture, or two independent working sets can evict each other.
    fn balance(&self, plan: &mut BTreeMap<&CanvasAssetDigest, (u32, bool)>) {
        let limit = Self::BUDGET - Self::PER_FRAME;
        // The common case is one editor with ample room. Avoid rebuilding
        // an identical demand map and looking every digest up a second time.
        if self.motion.len() == 1
            && plan
                .values()
                .map(|&(side, _)| CanvasTextureBand::bytes([side as usize; 2]) as u64)
                .sum::<u64>()
                <= limit as u64
        {
            return;
        }
        let mut demand = BTreeMap::<CanvasAssetDigest, u32>::new();
        for surface in self.motion.values() {
            for &(key, side) in &surface.demand {
                let current = demand.entry(key).or_default();
                *current = (*current).max(side);
            }
        }
        // Leave room for a frame of replacements. Estimate a square for
        // unknown aspect ratios and include bilinear-filter border rows.
        loop {
            let bytes: u64 = demand
                .values()
                .map(|&n| CanvasTextureBand::bytes([n as usize; 2]) as u64)
                .sum();
            if bytes <= limit as u64 {
                break;
            }
            let Some(largest) = demand.values().copied().max().filter(|&n| n > 1) else {
                break;
            };
            for side in demand.values_mut() {
                if *side == largest {
                    *side /= 2;
                }
            }
        }
        for (&key, (side, _)) in plan {
            if let Some(&target) = demand.get(key) {
                *side = target;
            }
        }
    }

    pub fn prepare(
        &mut self,
        surface: &CanvasPainter,
        assets: &CanvasAssets,
        doc: &CanvasDocument,
    ) {
        let ctx = surface.paint.ctx();
        let tick = ctx.cumulative_pass_nr();
        let frame = ctx.cumulative_frame_nr();
        if self.frame != frame {
            self.frame = frame;
            self.upload_bytes = 0;
        }
        if self.tick != tick {
            // Wait a complete layout pass before discarding an unseen job.
            // Another pane can still be using the same source in this frame.
            self.pending.retain(|_, job| {
                if job.seen == self.tick {
                    return true;
                }
                self.bytes -= job.staged_bytes();
                false
            });
            self.failed.retain(|_, (seen, _)| *seen == self.tick);
            self.motion.retain(|_, camera| camera.seen == self.tick);
            self.tick = tick;
            self.deferred = false;
        }
        let mut plan = Self::plan(
            doc,
            surface.view,
            ctx.pixels_per_point(),
            ctx.input(|i| i.max_texture_side),
        );
        let delay = CanvasMotion::observe(&mut self.motion, surface, &plan);
        self.balance(&mut plan);
        let mut ready = self.pending.is_empty();
        let pressure = self.bytes >= Self::BUDGET * 3 / 4;
        for (&key, &(side, _)) in &plan {
            if let Some((seen, _)) = self.failed.get_mut(key) {
                *seen = tick;
            }
            if let Some(entry) = self.loaded.get_mut(key) {
                entry.seen = tick;
                ready &= entry.sufficient(side, pressure);
            } else {
                ready = false;
            }
            // A zoom-out can make a detail job obsolete while the previous
            // preview still needs sharpening. Discard the oversized upload
            // even if the same source remains on screen.
            if let Some(job) = self.pending.get_mut(key)
                && job.side <= side
            {
                job.seen = tick;
            }
        }
        if ready {
            return;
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
                if self.loaded.get(key).is_some_and(|entry| entry.side != 0) == first
                    || self.failed.contains_key(key)
                    || self.pending.contains_key(key)
                {
                    continue;
                }
                if let Some(loaded) = self.loaded.get(key) {
                    if loaded.sufficient(side, self.bytes >= Self::BUDGET * 3 / 4) {
                        continue;
                    }
                    if loaded.side != 0 && loaded.side < side && !delay.is_zero() {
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
                let job = CanvasTextureRequest::start(
                    ctx,
                    assets,
                    key,
                    side,
                    svg,
                    first,
                    Arc::clone(&self.source_decodes),
                );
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
        for (&key, job) in &mut self.pending {
            if job.seen != self.tick {
                // Wait one full pass in case another pane needs this result.
                ctx.request_repaint_after(Duration::from_millis(24));
                continue;
            }
            if let Some(result) = job.poll() {
                ready.push((key, result));
            }
        }
        // Finish a partial detail level first. Small thumbnails can use any
        // remaining space. The byte counter spans repeated layout passes.
        ready.sort_unstable_by_key(|(_, result)| {
            result.as_ref().map_or((false, 0), |texture| {
                (texture.resident.bytes == 0, texture.resident.side)
            })
        });
        for (key, result) in ready {
            let mut texture = match result {
                Ok(texture) => texture,
                Err(error) => {
                    self.pending.remove(&key);
                    self.failed.insert(key, (self.tick, format!("{error:#}")));
                    continue;
                }
            };
            while let Some(image) = texture.remaining.front() {
                let incoming = image.pixels.len() * 4;
                if incoming > Self::PER_FRAME - self.upload_bytes || !self.make_room(key, incoming)
                {
                    break;
                }
                let Some(pixels) = texture.remaining.pop_front() else {
                    break;
                };
                let index = texture.resident.handles.len();
                let side = texture.resident.side;
                let handle = ctx.load_texture(
                    format!("canvas-{key}-{side}-{index}"),
                    pixels,
                    TextureOptions::LINEAR,
                );
                self.bytes += handle.byte_size();
                self.upload_bytes += handle.byte_size();
                texture.resident.push(handle);
            }
            if texture.remaining.is_empty() {
                self.pending.remove(&key);
                self.uploads += 1;
                self.publish(key, texture.resident);
            } else if let Some(job) = self.pending.get_mut(&key) {
                job.staged = Some(texture);
                ctx.request_repaint();
            }
        }
    }

    /// The original paste can still be encoding. Charge the provisional
    /// upload against this frame too. The preparation queue owns its memory
    /// until the regular cache takes over.
    pub fn upload_preview(
        &mut self,
        ctx: &Context,
        pixels: &mut Option<ColorImage>,
    ) -> Option<TextureHandle> {
        let incoming = pixels.as_ref()?.pixels.len() * 4;
        if self.upload_bytes + incoming > Self::PER_FRAME {
            ctx.request_repaint();
            return None;
        }
        let handle = ctx.load_texture("canvas-paste", pixels.take()?, TextureOptions::LINEAR);
        self.upload_bytes += handle.byte_size();
        Some(handle)
    }

    pub fn accept_preview(&mut self, key: &CanvasAssetDigest, texture: TextureHandle) {
        // Zero marks the sampled paste preview. A filtered level eventually
        // replaces it even while the camera is moving.
        if !self.loaded.contains_key(key) && self.make_room(*key, texture.byte_size()) {
            let mut level = CanvasResident::new(0, texture.size(), None);
            self.bytes += texture.byte_size();
            level.push(texture);
            self.publish(*key, level);
        }
    }

    fn publish(&mut self, key: CanvasAssetDigest, mut level: CanvasResident) {
        level.seen = self.tick;
        if let Some(old) = self.loaded.insert(key, level) {
            self.bytes -= old.bytes;
        }
    }

    /// Staged parts already occupy GPU memory. Account for them when they
    /// upload, and release their bytes on cancellation. Keep the visible
    /// predecessor until its replacement is complete.
    fn make_room(&mut self, key: CanvasAssetDigest, incoming: usize) -> bool {
        while self.bytes + incoming > Self::BUDGET {
            let Some(oldest) = self
                .loaded
                .iter()
                .filter(|(candidate, _)| **candidate != key)
                .min_by_key(|(_, level)| (level.seen, Reverse(level.bytes)))
                .map(|(&candidate, _)| candidate)
            else {
                return false;
            };
            if let Some(old) = self.loaded.remove(&oldest) {
                self.bytes -= old.bytes;
            }
        }
        true
    }
}

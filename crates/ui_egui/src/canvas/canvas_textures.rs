use super::canvas_painter::CanvasPainter;
use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use super::canvas_texture_plan::CanvasTexturePlan;
use super::canvas_texture_request::CanvasTextureRequest;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasDocument;
use eframe::egui::ColorImage;
use eframe::egui::Context;
use eframe::egui::TextureHandle;
#[cfg(test)]
use eframe::egui::TextureId;
use eframe::egui::TextureOptions;
use eframe::egui::ViewportId;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

/// One shared image level per distinct source across tabs and Overview. At most
/// three workers decode unrestricted images. Extra workers can serve
/// budgeted previews within the same frame of read-ahead.
/// All file reads, downsampling and color conversion run on blocking workers.
#[derive(Default)]
pub(super) struct CanvasTextures {
    loaded: HashMap<CanvasAssetDigest, CanvasResident>,
    pending: HashMap<CanvasAssetDigest, CanvasTextureRequest>,
    plan: CanvasTexturePlan,
    deferred: bool,
    failed: HashMap<CanvasAssetDigest, String>,
    bytes: usize,
    uploads: u64,
    requests: u64,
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
        self.failed.get(digest).map(String::as_str)
    }
    pub fn retry_image(&mut self, key: &CanvasAssetDigest) {
        self.failed.remove(key);
    }

    pub fn retry(&mut self) {
        self.failed.clear();
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    #[cfg(test)]
    pub fn requests(&self) -> u64 {
        self.requests
    }
    #[cfg(test)]
    pub fn uploads(&self) -> u64 {
        self.uploads
    }

    pub fn has_work(&self) -> bool {
        self.plan.active() || !self.pending.is_empty()
    }

    pub fn observe(&mut self, surface: &CanvasPainter, doc: &CanvasDocument) {
        self.plan.observe(surface, doc);
    }

    fn begin_frame(&mut self, ctx: &Context) {
        let frame = ctx.cumulative_frame_nr_for(ViewportId::ROOT);
        if self.frame != frame {
            self.frame = frame;
            self.upload_bytes = 0;
        }
    }

    /// Run once after all panes, including secondary windows. The visible
    /// set is now complete, so no timer is needed to poll another window's
    /// pending work. Workers signal the root when their pixels are ready.
    pub fn finish_pass(&mut self, ctx: &Context, assets: &CanvasAssets) {
        self.begin_frame(ctx);
        self.tick = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
        self.deferred = false;
        if self.pending.is_empty()
            && self.failed.is_empty()
            && self.plan.visible.iter().all(|(key, demand)| {
                self.loaded.get_mut(key).is_some_and(|image| {
                    image.seen = self.tick;
                    image.sufficient(demand.side, false)
                })
            })
        {
            self.plan.finish(self.tick);
            return;
        }
        self.failed.retain(|key, _| {
            if let Some(demand) = self.plan.visible.get_mut(key) {
                demand.failed = true;
                true
            } else {
                false
            }
        });
        if let Some(delay) = self.plan.resolve(&mut self.loaded, self.tick) {
            self.deferred = true;
            ctx.request_repaint_after_for(delay, ViewportId::ROOT);
        }
        let mut reclaiming = false;
        self.pending.retain(|key, job| {
            // A requested shrink can become obsolete even when the job
            // is smaller than the new demand. Never replace sufficient
            // detail after a neighboring image leaves the viewport.
            if self.plan.visible.get(key).is_some_and(|d| {
                !d.wait
                    && job.side <= d.side
                    && !self
                        .loaded
                        .get(key)
                        .is_some_and(|r| r.sufficient(d.side, d.shrink))
            }) {
                return true;
            }
            self.bytes -= job.staged_bytes();
            false
        });
        let uploads = self.uploads;
        self.receive(ctx);
        // The first level gives us the actual raster dimensions. Recompute
        // the budget with those dimensions before scheduling any refinement.
        // The newly published pixels will first be painted on the next pass.
        let published = uploads != self.uploads;
        self.deferred |= published;
        let mut reserved: usize = self
            .pending
            .values()
            .map(|job| CanvasTextureRequest::reservation(job.side))
            .sum();
        // Fill gaps before refining details. A frame of small mips can be
        // read ahead, but large jobs must not flood the upload queue.
        for first in [true, false] {
            if !first && published {
                break;
            }
            for (key, demand) in &self.plan.visible {
                let loaded = self.loaded.get(key);
                if loaded.is_some_and(|entry| entry.side != 0) == first {
                    continue;
                }
                if demand.wait {
                    reclaiming = true;
                    continue;
                }
                let side = demand.side;
                if self.failed.contains_key(key)
                    || self.pending.contains_key(key)
                    || loaded.is_some_and(|r| r.sufficient(side, demand.shrink))
                {
                    continue;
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
                    demand.svg,
                    first,
                    Arc::clone(&self.source_decodes),
                );
                self.pending.insert(*key, job);
            }
        }
        if reclaiming && self.pending.is_empty() {
            self.deferred = true;
            ctx.request_repaint();
        }
        self.plan.finish(self.tick);
    }

    #[cfg(test)]
    pub fn settled(&self) -> bool {
        self.pending.is_empty() && !self.deferred
    }

    fn fail(&mut self, ctx: &Context, key: CanvasAssetDigest, details: String) {
        self.pending.remove(&key);
        tracing::warn!(%key, error = %details, "Canvas image unavailable");
        self.failed.insert(key, details);
        ctx.request_repaint();
    }

    fn receive(&mut self, ctx: &Context) {
        let mut ready = Vec::new();
        for (&key, job) in &mut self.pending {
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
        let mut partial = false;
        for (key, result) in ready {
            let mut texture = match result {
                Ok(texture) => texture,
                Err(error) => {
                    self.fail(ctx, key, format!("{error:#}"));
                    continue;
                }
            };
            // A complete replacement must fit beside its predecessor. Only
            // one multi-frame upload can hold the staging reserve at a time.
            let outstanding =
                CanvasTextureBand::bytes(texture.resident.size) - texture.resident.bytes;
            let predecessor = self.loaded.get(&key).map_or(0, |r| r.bytes);
            if !partial {
                if !self.make_room(outstanding, predecessor) {
                    // A stable set will never make progress by repainting the
                    // same rejected bands. Preserve the visible level. Retry
                    // through the normal image recovery controls.
                    self.bytes -= texture.resident.bytes;
                    self.fail(
                        ctx,
                        key,
                        "Insufficient memory for another visible image. Zoom out and retry.".into(),
                    );
                    continue;
                }
                while let Some(image) = texture.remaining.front() {
                    let incoming = image.pixels.len() * 4;
                    if incoming > Self::PER_FRAME - self.upload_bytes {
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
            }
            if texture.remaining.is_empty() {
                self.pending.remove(&key);
                self.uploads += 1;
                self.publish(key, texture.resident);
                ctx.request_repaint();
            } else if let Some(job) = self.pending.get_mut(&key) {
                partial |= texture.resident.bytes != 0;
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
        self.begin_frame(ctx);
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
        if !self.loaded.contains_key(key)
            && self.bytes + texture.byte_size() <= CanvasTexturePlan::WORKING
        {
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

    /// The staging reserve can overlap a retiring predecessor, never an
    /// unrelated cached image. Otherwise several views visited separately
    /// can fill the reserve before the planner sees them together. Once
    /// those images all become visible, none could be evicted or replaced.
    fn make_room(&mut self, incoming: usize, retiring: usize) -> bool {
        let ceiling = CanvasTexturePlan::WORKING + retiring.min(Self::PER_FRAME);
        while self.bytes + incoming > ceiling {
            let Some(oldest) = self
                .loaded
                .iter()
                .filter(|(candidate, _)| !self.plan.visible.contains_key(*candidate))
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

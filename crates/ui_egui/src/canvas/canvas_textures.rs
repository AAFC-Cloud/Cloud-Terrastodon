use super::canvas_painter::CanvasPainter;
use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use super::canvas_texture_demand::CanvasTextureDemand;
use super::canvas_texture_plan::CanvasTexturePlan;
use super::canvas_texture_request::CanvasTextureRequest;
use super::canvas_texture_target::CanvasTextureTarget;
use super::canvas_thumbnail_pool::CanvasThumbnailPool;
use super::canvas_thumbnail_upload::CanvasThumbnailUpload;
use cloud_terrastodon_excalidraw::CanvasAsset;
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
use std::time::Duration;

/// One primary level per source and, when space allows, a filtered overview
/// for small panes. Both share the same upload and residency limits. At most
/// three workers decode unrestricted images. Extra workers can serve
/// budgeted previews within the same frame of read-ahead.
/// All file reads, downsampling and color conversion run on blocking workers.
#[derive(Default)]
pub(super) struct CanvasTextures {
    loaded: HashMap<CanvasAssetDigest, CanvasResident>,
    overviews: HashMap<CanvasAssetDigest, CanvasResident>,
    pending: HashMap<CanvasAssetDigest, CanvasTextureRequest>,
    plan: CanvasTexturePlan,
    thumbnails: CanvasThumbnailPool,
    reclaim_idle: bool,
    // None until the first retirement scan this root frame. A dropped
    // slot cannot be reused by another pane until the next frame.
    retired_slots: Option<bool>,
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
    pub fn individual() -> Self {
        Self::with_thumbnail_budget(0)
    }

    #[cfg(test)]
    pub fn with_thumbnail_budget(bytes: usize) -> Self {
        Self {
            thumbnails: CanvasThumbnailPool::new(bytes),
            ..Self::default()
        }
    }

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

    pub fn observe(&mut self, surface: &CanvasPainter) -> Duration {
        self.plan.observe(surface)
    }

    /// The last visible image may be waiting for its first level even
    /// when the save finished too quickly for a provisional texture.
    /// A warm tail cannot grow a page. The hint expires with this pass.
    pub fn note_pending_pastes(&mut self, doc: &CanvasDocument, pending: usize) {
        if let Some(last) = doc.drawing().elements.last()
            && let Some(file) = last.file_id.as_deref()
            && let Some(key) = doc.scene().asset(file).and_then(CanvasAsset::digest)
            && let Some(demand) = self.plan.visible.get_mut(key)
            && self.loaded.get(key).is_none_or(|level| level.side == 0)
        {
            demand.queued_pastes = demand.queued_pastes.max(pending);
        }
    }

    /// Collect demand as each visible image is drawn. A cropped or mirrored
    /// image asks for the size of the full source at this pane's scale.
    pub fn sample(
        &mut self,
        asset: &CanvasAsset,
        pixels: [f64; 2],
        max_side: usize,
        delay: Duration,
    ) -> Option<&CanvasResident> {
        let key = asset.digest()?;
        // Fit the actual aspect ratio once the preview reports its size.
        let ceiling = 1u32 << max_side.clamp(1, CanvasTextureBand::MAX_WIDTH).ilog2();
        let side = (pixels[0].max(pixels[1]).ceil().max(1.) as u32)
            .min(ceiling)
            .next_power_of_two();
        self.plan
            .visible
            .entry(*key)
            .or_insert_with(|| CanvasTextureDemand::new(asset))
            .include(side, pixels, delay);
        if let Some(small) = self.overviews.get_mut(key)
            && small.side >= side
        {
            small.seen = self.tick;
            return Some(small);
        }
        let level = self.loaded.get_mut(key)?;
        level.matched |= level.side == side;
        Some(level)
    }

    fn begin_frame(&mut self, ctx: &Context) {
        let frame = ctx.cumulative_frame_nr_for(ViewportId::ROOT);
        if self.frame != frame {
            self.frame = frame;
            self.upload_bytes = 0;
            self.bytes -= self.thumbnails.collect();
            self.retired_slots = None;
        }
    }

    /// Run once after all panes, including secondary windows. The visible
    /// set is now complete, so no timer is needed to poll another window's
    /// pending work. Workers signal the root when their pixels are ready.
    pub fn finish_pass(&mut self, ctx: &Context, assets: &CanvasAssets) {
        self.begin_frame(ctx);
        self.tick = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
        self.deferred = false;
        let mut needs_overview = false;
        if self.pending.is_empty()
            && self.failed.is_empty()
            && self.plan.visible.iter().all(|(key, demand)| {
                self.loaded.get_mut(key).is_some_and(|image| {
                    image.seen = self.tick;
                    needs_overview |= demand.needs_overview(image);
                    image.sufficient(demand.side, false)
                })
            })
        {
            if needs_overview {
                self.prepare_overviews(ctx, assets);
            }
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
        let sheets = self.thumbnails.bytes();
        let (target, wake) = self.plan.target(&self.loaded);
        if let Some(delay) = wake {
            self.deferred = true;
            ctx.request_repaint_after_for(delay, ViewportId::ROOT);
        }
        let (visible_bytes, pressure) =
            self.plan
                .resolve(&mut self.loaded, self.tick, sheets, target);
        if pressure && sheets > 0 {
            // Whole pages release their allocation at the next frame.
            // Wait for that before replacing any visible native images.
            // An idle drawing yields before a visible filtered overview.
            self.retire_thumbnails(ctx, false);
            if self.retired_slots != Some(true) {
                self.retire_thumbnails(ctx, true);
            }
            if self.retired_slots == Some(true) {
                self.deferred = true;
                self.plan.finish(self.tick);
                return;
            }
        }
        let mut reclaiming = false;
        self.pending.retain(|key, job| {
            // A pressure-driven shrink can become obsolete before upload.
            // Without pressure, preserve the current level until a sharper
            // replacement is ready, even if we still need more detail.
            if self.plan.visible.get(key).is_some_and(|d| {
                let resident = self.loaded.get(key);
                let satisfied = resident.is_some_and(|r| r.sufficient(d.side, d.shrink));
                if job.target == CanvasTextureTarget::Overview {
                    satisfied
                        && !d.wait
                        && !d.shrink
                        && job.side == d.smallest
                        && d.smallest_delay.is_zero()
                } else {
                    !d.wait
                        && job.side <= d.side
                        && !satisfied
                        && (d.shrink || resident.is_none_or(|r| job.side > r.side))
                }
            }) {
                return true;
            }
            self.bytes -= job.staged_bytes();
            false
        });
        let uploads = self.uploads;
        self.receive(ctx, visible_bytes);
        if self.reclaim_idle {
            self.retire_thumbnails(ctx, false);
            self.reclaim_idle = false;
        }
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
        let mut needs_refinement = false;
        for target in [
            CanvasTextureTarget::FirstPaint,
            CanvasTextureTarget::Replacement,
        ] {
            if target == CanvasTextureTarget::Replacement && (published || !needs_refinement) {
                break;
            }
            for (key, demand) in &self.plan.visible {
                if demand.wait {
                    reclaiming = true;
                    continue;
                }
                let side = demand.side;
                let loaded = self.loaded.get(key);
                if loaded.is_some_and(|r| r.sufficient(side, demand.shrink))
                    || self.failed.contains_key(key)
                    || self.pending.contains_key(key)
                {
                    continue;
                }
                // A paste or a pan usually exposes a handful of gaps in a
                // complete grid. Skip revisiting every ready source unless
                // some resident also needs a different resolution.
                let next = if loaded.is_some_and(|entry| entry.side != 0) {
                    CanvasTextureTarget::Replacement
                } else {
                    CanvasTextureTarget::FirstPaint
                };
                if next != target {
                    needs_refinement |= next == CanvasTextureTarget::Replacement;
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
                    target,
                    Arc::clone(&self.source_decodes),
                );
                self.pending.insert(*key, job);
            }
        }
        // Each published upload already requested a repaint in receive.
        // A wait without a job or a publication still needs a new plan.
        if reclaiming && !published && self.pending.is_empty() {
            self.deferred = true;
            ctx.request_repaint();
        }
        if self.pending.is_empty() && !self.deferred {
            self.prepare_overviews(ctx, assets);
        }
        self.plan.finish(self.tick);
    }

    /// egui's linear sampler cannot filter a whole screenshot into a tiny
    /// rectangle. Once motion and primary work settle, seek the matching
    /// filtered level. Never evict another image to make room for this one.
    fn prepare_overviews(&mut self, ctx: &Context, assets: &CanvasAssets) {
        let mut available = CanvasTexturePlan::WORKING
            .saturating_sub(self.bytes)
            .min(Self::PER_FRAME);
        let mut wake = Duration::MAX;
        for (key, demand) in &self.plan.visible {
            let side = demand.smallest;
            if demand.failed {
                continue;
            }
            let Some(primary) = self.loaded.get(key) else {
                continue;
            };
            if !demand.needs_overview(primary)
                || self
                    .overviews
                    .get(key)
                    .is_some_and(|small| small.side == side)
            {
                continue;
            }
            let cost = CanvasTextureRequest::reservation(side);
            if cost > available {
                continue;
            }
            if !demand.smallest_delay.is_zero() {
                wake = wake.min(demand.smallest_delay);
                continue;
            }
            available -= cost;
            self.requests += 1;
            let job = CanvasTextureRequest::start(
                ctx,
                assets,
                key,
                side,
                demand.svg,
                CanvasTextureTarget::Overview,
                Arc::clone(&self.source_decodes),
            );
            self.pending.insert(*key, job);
        }
        if wake != Duration::MAX {
            self.deferred = true;
            ctx.request_repaint_after_for(wake, ViewportId::ROOT);
        }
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

    /// Retire after all panes have declared their visibility. A slot stays
    /// charged until the next root frame, even if this pass used its pixels.
    fn retire_thumbnails(&mut self, ctx: &Context, include_visible_overviews: bool) {
        let before = self.loaded.len() + self.overviews.len();
        self.loaded
            .retain(|key, level| level.sheet.is_none() || self.plan.visible.contains_key(key));
        self.overviews.retain(|key, level| {
            level.sheet.is_none()
                || (!include_visible_overviews && self.plan.visible.contains_key(key))
        });
        let retired = self.loaded.len() + self.overviews.len() < before;
        self.retired_slots = Some(retired || self.retired_slots == Some(true));
        if retired {
            self.deferred = true;
            ctx.request_repaint();
        }
    }

    /// Charge the full allocation and every padded partial upload. Visible
    /// detail takes precedence. An unused warm texture can yield to a page.
    fn pack_thumbnail(
        &mut self,
        ctx: &Context,
        key: &CanvasAssetDigest,
        image: &ColorImage,
        level: &mut CanvasResident,
        visible_bytes: usize,
        max_side: usize,
    ) -> CanvasThumbnailUpload {
        let Some(mut layout) = self
            .plan
            .thumbnail_layout(key, image.size, &self.loaded, max_side)
        else {
            return CanvasThumbnailUpload::Dedicated;
        };
        let remaining = Self::PER_FRAME - self.upload_bytes;
        if let Some(upload) = self.thumbnails.reuse(layout, image, level, remaining) {
            return upload;
        }
        if layout.rows == 0 {
            return CanvasThumbnailUpload::Dedicated;
        }
        let headroom = CanvasTexturePlan::WORKING
            .saturating_sub(visible_bytes)
            .saturating_sub(self.thumbnails.bytes());
        let requested = layout.rows;
        layout.limit_rows(self.thumbnails.available().min(headroom));
        // Let a whole group use one page when another drawing still
        // occupies the last row. Never retire a page just to reserve
        // speculative slots for future paste arrivals.
        if layout.rows < requested
            && self.thumbnails.bytes() > 0
            && self
                .plan
                .active_group(key)
                .is_some_and(|group| group.needs_more_slots(&layout))
        {
            if self.retired_slots.is_none() {
                self.retire_thumbnails(ctx, false);
            }
            if self.retired_slots == Some(true) {
                return CanvasThumbnailUpload::Defer;
            }
        }
        if layout.rows == 0 {
            return CanvasThumbnailUpload::Dedicated;
        }
        let allocation = layout.bytes();
        if allocation > remaining {
            return CanvasThumbnailUpload::Defer;
        }
        if !self.make_room(allocation, 0) || !self.thumbnails.start_page(ctx, layout, image, level)
        {
            return CanvasThumbnailUpload::Dedicated;
        }
        if let Some(group) = self.plan.active_group(key) {
            group.started_page();
        }
        self.bytes += allocation;
        CanvasThumbnailUpload::Packed(allocation)
    }

    fn receive(&mut self, ctx: &Context, mut visible_bytes: usize) {
        let max_side = ctx.input(|i| i.max_texture_side);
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
            let overview = self
                .pending
                .get(&key)
                .is_some_and(|job| job.target == CanvasTextureTarget::Overview);
            if overview && self.bytes + outstanding > CanvasTexturePlan::WORKING {
                // A new primary upload may have consumed the headroom.
                self.bytes -= texture.resident.bytes;
                self.pending.remove(&key);
                continue;
            }
            let predecessor = self.loaded.get(&key).map_or(0, |r| r.bytes);
            // A packed image needs no individual reservation. A deferred
            // one keeps its decoded pixels in the existing staged request.
            let mut defer = false;
            if !partial
                && !overview
                && self.thumbnails.enabled()
                && texture.resident.handles.is_empty()
                && texture.remaining.len() == 1
                && let Some(image) = texture.remaining.front()
            {
                match self.pack_thumbnail(
                    ctx,
                    &key,
                    image,
                    &mut texture.resident,
                    visible_bytes,
                    max_side,
                ) {
                    CanvasThumbnailUpload::Packed(bytes) => {
                        self.upload_bytes += bytes;
                        texture.remaining.clear();
                    }
                    CanvasThumbnailUpload::Defer => defer = true,
                    CanvasThumbnailUpload::Dedicated => {}
                }
            }
            if !partial && !defer && !texture.remaining.is_empty() {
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
                if overview {
                    self.keep_overview(key, texture.resident);
                } else {
                    // Once a level moves onto a page, later groups must
                    // not pay for both its old reservation and the page.
                    if let Some(demand) = self.plan.visible.get(&key) {
                        visible_bytes -= demand.reserved_bytes(self.loaded.get(&key));
                        visible_bytes += demand.reserved_bytes(Some(&texture.resident));
                    }
                    if let Some(group) = self.plan.active_group(&key) {
                        group.assigned();
                    }
                    self.publish(key, texture.resident);
                }
                ctx.request_repaint();
            } else if let Some(job) = self.pending.get_mut(&key) {
                partial |= texture.resident.bytes != 0;
                job.staged = Some(texture);
                ctx.request_repaint();
            }
        }
        self.thumbnails.flush();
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
        let side = level.side;
        if self
            .overviews
            .get(&key)
            .is_some_and(|small| small.side >= side)
            && let Some(small) = self.overviews.remove(&key)
        {
            self.bytes -= small.bytes;
        }
        if let Some(old) = self.loaded.insert(key, level) {
            if old.matched
                && old.side < side
                && old.side <= CanvasAssets::MAX_CACHED_SIDE
                && self.bytes <= CanvasTexturePlan::WORKING
            {
                self.keep_overview(key, old);
            } else {
                self.bytes -= old.bytes;
            }
        }
    }

    fn keep_overview(&mut self, key: CanvasAssetDigest, mut level: CanvasResident) {
        level.seen = self.tick;
        if let Some(old) = self.overviews.insert(key, level) {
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
            // A sheet remains charged until its last slot retires next
            // frame. Evicting its individual slots here cannot free bytes.
            self.reclaim_idle = self.thumbnails.bytes() > 0;
            // Optional filtered levels yield to every primary, even if their
            // pane is still visible. Its primary is always a usable fallback.
            if let Some(key) = self
                .overviews
                .iter()
                .filter(|(_, level)| level.bytes > 0)
                .min_by_key(|(key, level)| {
                    (
                        self.plan.visible.contains_key(*key),
                        level.seen,
                        Reverse(level.bytes),
                    )
                })
                .map(|(&key, _)| key)
                && let Some(old) = self.overviews.remove(&key)
            {
                self.bytes -= old.bytes;
                continue;
            }
            let Some(oldest) = self
                .loaded
                .iter()
                .filter(|(candidate, level)| {
                    level.bytes > 0 && !self.plan.visible.contains_key(*candidate)
                })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::canvas_benchmark::pressure::thumbnail_grid;
    use crate::canvas::canvas_benchmark::upload_bytes;
    use cloud_terrastodon_excalidraw::CanvasStore;
    use eframe::egui::Color32;
    use eyre::Result;
    use tokio::time::timeout;

    // Stage the actual worker results so both uploads arrive in one pass,
    // regardless of processor load and the order in which the jobs finish.
    async fn wait_for_tiles(textures: &mut CanvasTextures) -> Result<()> {
        timeout(Duration::from_secs(10), async {
            for job in textures.pending.values_mut() {
                loop {
                    if let Some(value) = job.poll() {
                        job.staged = Some(value?);
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            }
            eyre::Ok(())
        })
        .await?
    }

    #[tokio::test]
    async fn speculative_paste_space_leaves_an_idle_grid_reusable() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let assets = CanvasStore::new(temp.path().to_owned()).assets();
        let first = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 4)?;
        let second = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 5)?;
        let ctx = Context::default();
        let row = 16 * 66 * 38 * 4;
        let mut textures = CanvasTextures::with_thumbnail_budget(2 * row);
        for (doc, queued) in [(&first, 0), (&second, 16), (&first, 0)] {
            for _ in 0..2 {
                let mut output = ctx.run_ui(Default::default(), |_| {
                    for item in &doc.drawing().elements {
                        let file = doc.scene().asset(item.file_id.as_deref().unwrap()).unwrap();
                        textures.sample(file, [64., 36.], 2048, Duration::ZERO);
                    }
                    textures.note_pending_pastes(doc, queued);
                    textures.finish_pass(&ctx, &assets);
                });
                output.textures_delta.clear();
                wait_for_tiles(&mut textures).await?;
            }
        }
        assert_eq!(textures.requests(), 32, "The first grid must remain cached");
        assert_eq!(textures.bytes(), 2 * row);
        Ok(())
    }

    #[tokio::test]
    async fn retained_detail_and_simultaneous_pastes_share_the_working_set() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let assets = CanvasStore::new(temp.path().to_owned()).assets();
        let detail = thumbnail_grid(&assets, 29, 1024, 1024., |_| 1024, 6)?;
        let small = thumbnail_grid(&assets, 64, 64, 64., |_| 64, 7)?;
        let large = thumbnail_grid(&assets, 16, 128, 128., |_| 128, 8)?;
        let ctx = Context::default();
        let mut textures = CanvasTextures::default();
        let paint = |textures: &mut CanvasTextures, panes: &[(&CanvasDocument, f64, usize)]| {
            let mut output = ctx.run_ui(Default::default(), |_| {
                for &(doc, side, queued) in panes {
                    for item in &doc.drawing().elements {
                        let file = doc.scene().asset(item.file_id.as_deref().unwrap()).unwrap();
                        textures.sample(file, [side; 2], 2048, Duration::ZERO);
                    }
                    textures.note_pending_pastes(doc, queued);
                }
                textures.finish_pass(&ctx, &assets);
            });
            assert!(upload_bytes(&output) <= CanvasTextures::PER_FRAME);
            output.textures_delta.clear();
            let bytes = ctx
                .tex_manager()
                .read()
                .allocated()
                .filter(|(_, meta)| meta.name.starts_with("canvas-"))
                .map(|(_, meta)| meta.bytes_used())
                .sum::<usize>();
            assert_eq!(bytes, textures.bytes());
            assert!(bytes <= CanvasTextures::BUDGET);
        };
        let settle = async |textures: &mut CanvasTextures,
                            panes: &[(&CanvasDocument, f64, usize)]| {
            timeout(Duration::from_secs(45), async {
                loop {
                    paint(textures, panes);
                    if textures.settled() {
                        break;
                    }
                    wait_for_tiles(textures).await?;
                }
                eyre::Ok(())
            })
            .await?
        };
        settle(&mut textures, &[(&detail, 1024., 0)]).await?;
        assert_eq!(textures.bytes(), 116 * 1024 * 1024);

        // Keep the 29 sharper levels. Two MiB of arriving tiles fit, but
        // doubling both pages for speculative arrivals would cost 4.19 MiB.
        let panes = [(&large, 128., 16), (&small, 64., 64), (&detail, 512., 0)];
        let before = textures.requests();
        paint(&mut textures, &panes);
        assert_eq!(textures.pending.len(), 80);
        wait_for_tiles(&mut textures).await?;
        paint(&mut textures, &panes);
        paint(&mut textures, &panes);
        assert!(textures.settled());
        assert_eq!(textures.requests() - before, 80);
        assert_eq!(textures.loaded.len(), 109);
        let sharp = |textures: &CanvasTextures| {
            textures
                .loaded
                .values()
                .filter(|r| r.size == [1024; 2])
                .count()
        };
        assert_eq!(sharp(&textures), 29);
        let packed = textures
            .loaded
            .values()
            .filter(|r| r.sheet.is_some())
            .count();
        let pages = ctx
            .tex_manager()
            .read()
            .allocated()
            .filter(|(_, meta)| meta.name.starts_with("canvas-"))
            .count()
            - 29;
        println!(
            "CTCANVAS retained=29 packed={packed} textures={pages} bytes={}",
            textures.bytes()
        );
        assert_eq!((packed, pages), (80, 2));
        // Hide both grids and ask for 2 MiB of new pixels. Those can fit
        // beside the original detail if the now-idle pages yield first.
        let replacement = thumbnail_grid(&assets, 2, 512, 512., |_| 512, 9)?;
        let before = textures.requests();
        let panes = [(&detail, 512., 0), (&replacement, 512., 0)];
        settle(&mut textures, &panes).await?;
        assert_eq!(textures.requests() - before, 2, "Reloaded visible detail");
        assert_eq!(sharp(&textures), 29);
        assert_eq!(textures.loaded.len(), 31);
        assert_eq!(textures.bytes(), 118 * 1024 * 1024);
        Ok(())
    }

    #[tokio::test]
    async fn fitted_previews_leave_room_for_an_adjacent_thumbnail_grid() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let assets = CanvasStore::new(temp.path().to_owned()).assets();
        let grid = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 5)?;
        let detail = thumbnail_grid(&assets, 2, 256, 4096., |_| 144, 9)?;
        let ctx = Context::default();
        let mut textures = CanvasTextures::default();
        let paint = |textures: &mut CanvasTextures| {
            let mut output = ctx.run_ui(Default::default(), |_| {
                // The two 4K square estimates exceed the entire working
                // set. Only their first previews are scheduled this pass.
                for (doc, pixels) in [(&detail, [4096., 2304.]), (&grid, [64., 36.])] {
                    for element in &doc.drawing().elements {
                        let file = doc
                            .scene()
                            .asset(element.file_id.as_deref().unwrap())
                            .unwrap();
                        textures.sample(file, pixels, 4096, Duration::ZERO);
                    }
                }
                textures.finish_pass(&ctx, &assets);
            });
            let uploaded = upload_bytes(&output);
            output.textures_delta.clear();
            assert!(uploaded <= CanvasTextures::PER_FRAME);
        };
        paint(&mut textures);
        assert_eq!(textures.pending.len(), 18);
        wait_for_tiles(&mut textures).await?;
        paint(&mut textures);
        assert_eq!(textures.loaded.len(), 18);
        let packed = textures
            .loaded
            .values()
            .filter(|image| image.sheet.is_some())
            .count();
        assert_eq!(packed, 16);
        assert_eq!(textures.thumbnails.bytes(), 16 * 66 * 38 * 4);
        paint(&mut textures);
        assert!(textures.settled());
        assert_eq!(textures.requests(), 18);
        Ok(())
    }

    #[tokio::test]
    async fn queued_arrivals_reserve_only_available_rows_after_filling_old_slots() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let assets = CanvasStore::new(temp.path().to_owned()).assets();
        let doc = thumbnail_grid(&assets, 17, 64, 64., |_| 36, 5)?;
        let files = doc
            .drawing()
            .elements
            .iter()
            .map(|item| doc.scene().asset(item.file_id.as_deref().unwrap()).unwrap())
            .collect::<Vec<_>>();
        let tail = files[16].digest().unwrap();
        let ctx = Context::default();
        let paint = |textures: &mut CanvasTextures, count| {
            let mut output = ctx.run_ui(Default::default(), |_| {
                for asset in files.iter().take(count) {
                    textures.sample(asset, [64., 36.], 2048, Duration::ZERO);
                }
                if count == 17 {
                    textures.note_pending_pastes(&doc, 500);
                }
                textures.finish_pass(&ctx, &assets);
            });
            let uploaded = upload_bytes(&output);
            output.textures_delta.clear();
            assert!(uploaded <= CanvasTextures::PER_FRAME);
        };
        let row = 16 * 66 * 38 * 4;
        let mut allocations = Vec::new();
        for (reuse, preview, capacity) in [(true, true, 4), (false, true, 2), (false, false, 4)] {
            let mut textures = CanvasTextures::with_thumbnail_budget(capacity * row);
            paint(&mut textures, 16);
            wait_for_tiles(&mut textures).await?;
            paint(&mut textures, 16);
            assert_eq!(textures.bytes(), row);
            if reuse {
                // Evict a single packed source. Its slot will be available
                // again on the frame where the two new jobs are requested.
                let removed = textures.loaded.remove(files[0].digest().unwrap()).unwrap();
                assert_eq!(removed.bytes, 0);
            }
            if preview {
                let tile = ctx.load_texture(
                    "canvas-paste",
                    ColorImage::filled([1, 1], Color32::WHITE),
                    TextureOptions::LINEAR,
                );
                textures.accept_preview(tail, tile);
            }
            paint(&mut textures, 17);
            assert_eq!(textures.pending.len(), if reuse { 2 } else { 1 });
            wait_for_tiles(&mut textures).await?;
            paint(&mut textures, 17);
            assert_eq!(textures.loaded.len(), 17);
            let packed = textures
                .loaded
                .values()
                .filter(|image| image.sheet.is_some())
                .count();
            allocations.push((textures.thumbnails.bytes() / row, packed));
        }
        // The old row stays. The new page reserves two rows if they fit,
        // one if the pool is tight, even when there was no paste preview.
        assert_eq!(allocations, [(3, 17), (2, 17), (3, 17)]);
        Ok(())
    }
}

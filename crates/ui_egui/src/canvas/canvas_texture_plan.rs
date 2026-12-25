use super::canvas_motion::CanvasMotion;
use super::canvas_painter::CanvasPainter;
use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use super::canvas_texture_demand::CanvasTextureDemand;
use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasRaster;
use eframe::egui::Id;
use std::collections::BinaryHeap;
use std::collections::HashMap;
use std::time::Duration;

/// A frame is planned after the portal has painted every visible pane.
/// No view inherits a previous frame's scale or visibility decisions.
#[derive(Default)]
pub(super) struct CanvasTexturePlan {
    pub visible: HashMap<CanvasAssetDigest, CanvasTextureDemand>,
    cameras: HashMap<Id, CanvasMotion>,
}

impl CanvasTexturePlan {
    // At least one frame of staging must fit beside a complete working set.
    pub const WORKING: usize = CanvasTextures::BUDGET - CanvasTextures::PER_FRAME;

    pub fn active(&self) -> bool {
        !self.cameras.is_empty()
    }

    pub fn observe(&mut self, surface: &CanvasPainter, doc: &CanvasDocument) {
        let ctx = surface.paint.ctx();
        let delay = CanvasMotion::observe(&mut self.cameras, surface);
        let visible = surface.view.bounds();
        let ppp = f64::from(ctx.pixels_per_point());
        let max_side = ctx.input(|i| i.max_texture_side);
        // Fit the actual aspect ratio after the preview reports its size.
        // A panorama may be much wider than a square of equal cost.
        let ceiling = 1u32 << max_side.clamp(1, CanvasTextureBand::MAX_WIDTH).ilog2();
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
            let Some(&key) = asset.digest() else { continue };
            let source = item.image_source_bounds();
            let pixels = source.width.max(source.height) * surface.view.zoom * ppp;
            let side = (pixels.ceil().max(1.) as u32)
                .min(ceiling)
                .next_power_of_two();
            self.visible
                .entry(key)
                .or_insert_with(|| CanvasTextureDemand::new(asset.is_svg()))
                .include(side, delay);
        }
    }

    pub fn finish(&mut self, tick: u64) {
        self.cameras.retain(|_, camera| camera.seen == tick);
        self.visible.clear();
    }

    /// Lower the largest allocation first, with the digest as a stable tie
    /// breaker. Once a preview is available, a 16:9 screenshot costs only its
    /// true pixel footprint, including overlapping texture band borders.
    fn fit(&mut self, loaded: &HashMap<CanvasAssetDigest, CanvasResident>) {
        let mut bytes = self
            .visible
            .iter()
            .map(|(k, d)| d.bytes(loaded.get(k)) as u64)
            .sum::<u64>();
        if bytes <= Self::WORKING as u64 {
            return;
        }
        // At high zoom a square estimate can exceed the entire budget.
        // Obtain the visible previews first. Scheduling a 2048-pixel
        // refinement under that provisional square estimate can decode the
        // same source twice when the native 16:9 resolution actually fits.
        if self.visible.iter().any(|(key, demand)| {
            !demand.failed
                && !demand.svg
                && demand.side > CanvasRaster::PREVIEW_SIDE
                && loaded.get(key).is_none_or(|r| r.original.is_none())
        }) {
            bytes = 0;
            for (key, demand) in &mut self.visible {
                let current = loaded.get(key);
                if !demand.svg {
                    demand.side = demand.side.min(
                        current
                            .map_or(0, |r| r.side)
                            .max(CanvasRaster::PREVIEW_SIDE),
                    );
                }
                bytes += demand.bytes(current) as u64;
            }
            if bytes <= Self::WORKING as u64 {
                return;
            }
        }
        let mut largest: BinaryHeap<_> = self
            .visible
            .iter()
            .filter(|(_, d)| d.side > 1 && !d.failed)
            .map(|(&k, d)| (d.bytes(loaded.get(&k)), k))
            .collect();
        while bytes > Self::WORKING as u64 {
            let Some((previous, key)) = largest.pop() else {
                break;
            };
            let Some(demand) = self.visible.get_mut(&key) else {
                continue;
            };
            demand.side /= 2;
            let smaller = demand.bytes(loaded.get(&key));
            bytes = bytes.saturating_sub(previous as u64) + smaller as u64;
            if demand.side > 1 {
                largest.push((smaller, key));
            }
        }
    }

    /// Preserve the highest scale requested by an idle surface, even while
    /// another surface moves. A moving surface can still obtain a first
    /// preview. An existing preview remains in place until motion settles.
    pub fn resolve(
        &mut self,
        loaded: &mut HashMap<CanvasAssetDigest, CanvasResident>,
        tick: u64,
    ) -> Option<Duration> {
        self.fit(loaded);
        let mut wake = Duration::MAX;
        for (key, demand) in &mut self.visible {
            if demand.failed {
                continue;
            }
            let resident = loaded.get(key);
            if let Some(image) = resident
                && image.sufficient(demand.side, false)
            {
                continue;
            }
            if demand.settled < demand.side {
                let current = resident.map_or(0, |r| r.side);
                let side = demand.settled.max(current).max(if current == 0 {
                    CanvasRaster::PREVIEW_SIDE
                } else {
                    0
                });
                if side < demand.side {
                    demand.side = side;
                    wake = wake.min(demand.delay);
                }
            }
        }
        let mut active = 0;
        let mut peak = 0;
        for (key, demand) in &self.visible {
            let current = loaded.get_mut(key);
            let wanted = demand.bytes(current.as_deref());
            let bytes = current.map_or(0, |image| {
                image.seen = tick;
                image.bytes
            });
            active += bytes;
            peak += bytes.max(wanted);
        }
        // If a predecessor and its replacement would overlap the budget,
        // first narrow that one source to its cached detail. Avoid evicting
        // unrelated visible images or abandoning a partially uploaded level.
        let mut shrinking = false;
        for (key, demand) in &mut self.visible {
            if demand.failed {
                continue;
            }
            let Some(old) = loaded.get(key) else { continue };
            let wanted = demand.bytes(Some(old));
            let oversized =
                peak > Self::WORKING && old.bytes > wanted && !old.sufficient(demand.side, true);
            let overlap = old.bytes > CanvasTextures::PER_FRAME
                && peak.min(Self::WORKING) + old.bytes > CanvasTextures::BUDGET
                && !old.sufficient(demand.side, false);
            if oversized || overlap {
                if overlap || active + wanted > CanvasTextures::BUDGET {
                    demand.side = demand.side.min(1024);
                }
                demand.shrink = true;
                shrinking = true;
            }
        }
        // Reclaim excess resolution before admitting more detail. Keep all
        // sources in the visibility set so the LRU cannot evict a neighbor.
        if shrinking {
            for demand in self.visible.values_mut() {
                demand.wait = !demand.shrink;
            }
        }
        (wake != Duration::MAX).then_some(wake)
    }
}

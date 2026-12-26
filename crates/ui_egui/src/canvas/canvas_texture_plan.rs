use super::canvas_motion::CanvasMotion;
use super::canvas_painter::CanvasPainter;
use super::canvas_resident::CanvasResident;
use super::canvas_texture_demand::CanvasTextureDemand;
use super::canvas_texture_sheet::CanvasTextureSheet;
use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasRaster;
use eframe::egui::Id;
use std::collections::BinaryHeap;
use std::collections::HashMap;
use std::time::Duration;

// A pressure-driven replacement must fit into one frame of staging
// while the previous level is still visible. The square is the worst case.
const _: () =
    assert!((CanvasAssets::MAX_CACHED_SIDE as usize).pow(2) * 4 <= CanvasTextures::PER_FRAME);

/// A frame is planned after the portal has painted every visible pane.
/// No view inherits a previous frame's scale or visibility decisions.
#[derive(Default)]
pub(super) struct CanvasTexturePlan {
    pub visible: HashMap<CanvasAssetDigest, CanvasTextureDemand>,
    cameras: HashMap<Id, CanvasMotion>,
    // Created only if a new thumbnail page is requested this pass.
    thumbnail_groups: Vec<[u16; CanvasTextureSheet::SIDE.ilog2() as usize + 1]>,
}

impl CanvasTexturePlan {
    // At least one frame of staging must fit beside a complete working set.
    pub const WORKING: usize = CanvasTextures::BUDGET - CanvasTextures::PER_FRAME;

    pub fn active(&self) -> bool {
        !self.cameras.is_empty()
    }

    pub fn observe(&mut self, surface: &CanvasPainter) -> Duration {
        CanvasMotion::observe(&mut self.cameras, surface)
    }

    pub fn finish(&mut self, tick: u64) {
        self.cameras.retain(|_, camera| camera.seen == tick);
        self.visible.clear();
        self.thumbnail_groups.clear();
    }

    /// A lone icon in a detailed drawing does not need a page. Count
    /// neighbors at this level in the same span of the painter's order.
    pub fn thumbnail_slots(&mut self, ordinal: usize, side: usize) -> usize {
        if self.thumbnail_groups.is_empty() {
            self.thumbnail_groups.resize(
                self.visible.len().div_ceil(CanvasTextureSheet::SLOTS),
                [0; CanvasTextureSheet::SIDE.ilog2() as usize + 1],
            );
            for demand in self.visible.values() {
                if !demand.failed
                    && (1..=CanvasTextureSheet::SIDE).contains(&(demand.side as usize))
                {
                    let group = demand.ordinal / CanvasTextureSheet::SLOTS;
                    self.thumbnail_groups[group][demand.side.ilog2() as usize] += 1;
                }
            }
        }
        let group = ordinal / CanvasTextureSheet::SLOTS;
        let band = side.ilog2() as usize;
        let count = usize::from(self.thumbnail_groups[group][band]);
        // A burst crosses a page boundary one image at a time. If the
        // preceding page is entirely at this scale, reserve the first row
        // immediately. Sparse icons still use dedicated textures.
        if count >= CanvasTextureSheet::ROW {
            count.next_power_of_two()
        } else if group > 0
            && usize::from(self.thumbnail_groups[group - 1][band]) == CanvasTextureSheet::SLOTS
        {
            CanvasTextureSheet::ROW
        } else {
            0
        }
    }

    pub fn target_bytes(&self, loaded: &HashMap<CanvasAssetDigest, CanvasResident>) -> u64 {
        self.visible
            .iter()
            .map(|(k, d)| d.bytes(loaded.get(k)) as u64)
            .sum()
    }

    /// Lower the largest allocation first, with the digest as a stable tie
    /// breaker. Once a preview is available, a 16:9 screenshot costs only its
    /// true pixel footprint, including overlapping texture band borders.
    fn fit(
        &mut self,
        loaded: &HashMap<CanvasAssetDigest, CanvasResident>,
        sheets: usize,
        target: u64,
    ) {
        let mut bytes = target + sheets as u64;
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
            bytes = sheets as u64;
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
        sheets: usize,
        target: u64,
    ) -> Option<Duration> {
        self.fit(loaded, sheets, target);
        let mut wake = Duration::MAX;
        let mut active = sheets;
        let mut peak = sheets;
        let mut largest = 0;
        for (key, demand) in &mut self.visible {
            let resident = loaded.get_mut(key);
            if !demand.failed
                && demand.settled < demand.side
                && resident
                    .as_ref()
                    .is_none_or(|image| !image.sufficient(demand.side, false))
            {
                let current = resident.as_ref().map_or(0, |r| r.side);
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
            let wanted = demand.bytes(resident.as_deref());
            let bytes = resident.map_or(0, |image| {
                image.seen = tick;
                image.bytes
            });
            active += bytes;
            peak += bytes.max(wanted);
            largest = largest.max(bytes);
        }
        let wake = (wake != Duration::MAX).then_some(wake);
        // If the whole visible set fits even while replacing its largest
        // resident, no image needs to yield resolution to a neighbor.
        if peak <= Self::WORKING && peak + largest <= CanvasTextures::BUDGET {
            return wake;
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
                    demand.side = demand.side.min(CanvasAssets::MAX_CACHED_SIDE);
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
        wake
    }
}

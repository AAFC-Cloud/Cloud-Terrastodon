use super::canvas_motion::CanvasMotion;
use super::canvas_painter::CanvasPainter;
use super::canvas_resident::CanvasResident;
use super::canvas_texture_demand::CanvasTextureDemand;
use super::canvas_textures::CanvasTextures;
use super::canvas_thumbnail_group::CanvasThumbnailGroup;
use super::canvas_thumbnail_layout::CanvasThumbnailLayout;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasRaster;
use eframe::egui::Id;
use indexmap::IndexMap;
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
    // Keep reads in painter order so the first frame fills neighboring
    // slots instead of opening mostly empty pages across the entire grid.
    pub visible: IndexMap<CanvasAssetDigest, CanvasTextureDemand>,
    cameras: HashMap<Id, CanvasMotion>,
    // Created only if a new thumbnail page is requested this pass.
    thumbnail_groups: HashMap<(usize, u32), CanvasThumbnailGroup>,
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

    fn thumbnail_group(&self, key: &CanvasAssetDigest) -> Option<(usize, u32)> {
        let (ordinal, _, demand) = self.visible.get_full(key)?;
        Some(CanvasThumbnailGroup::key(ordinal, demand.thumbnail_side()))
    }

    pub fn active_group(&mut self, key: &CanvasAssetDigest) -> Option<&mut CanvasThumbnailGroup> {
        if self.thumbnail_groups.is_empty() {
            return None;
        }
        let group = self.thumbnail_group(key)?;
        self.thumbnail_groups.get_mut(&group)
    }

    pub fn thumbnail_layout(
        &mut self,
        key: &CanvasAssetDigest,
        size: [usize; 2],
        loaded: &HashMap<CanvasAssetDigest, CanvasResident>,
        max_side: usize,
    ) -> Option<CanvasThumbnailLayout> {
        if size
            .iter()
            .any(|&n| n == 0 || n > CanvasThumbnailLayout::MAX_SIDE)
        {
            return None;
        }
        let (group, side) = self.thumbnail_group(key)?;
        // A growing paste usually needs just the page at the tail. Walk
        // its neighbors once, leaving unrelated warm groups untouched.
        let capacity = CanvasThumbnailGroup::capacity(side);
        let start = group * capacity;
        let visible = self.visible.as_slice();
        let member =
            |demand: &CanvasTextureDemand| !demand.failed && demand.thumbnail_side() == side;
        let cohort = self
            .thumbnail_groups
            .entry((group, side))
            .or_insert_with(|| {
                let mut cohort = CanvasThumbnailGroup::default();
                for (digest, demand) in &visible[start..(start + capacity).min(visible.len())] {
                    if member(demand) {
                        cohort.include(demand, loaded.get(digest));
                    }
                }
                cohort
            });
        let continuation =
            cohort.short() && group > 0 && visible[start - capacity..start].values().all(member);
        cohort.layout((group, side), continuation, size, max_side)
    }

    /// Budget only what can be requested now. A transient detail level
    /// must not evict the previews needed when a gesture returns to fit.
    /// Keep the highest settled request in another pane and allow a first
    /// preview for an image that has never been visible before.
    pub fn target(
        &mut self,
        loaded: &HashMap<CanvasAssetDigest, CanvasResident>,
    ) -> (u64, Option<Duration>) {
        let mut target = 0;
        let mut wake = Duration::MAX;
        for (key, demand) in &mut self.visible {
            let resident = loaded.get(key);
            if !demand.failed
                && demand.settled < demand.side
                && resident.is_none_or(|image| !image.sufficient(demand.side, false))
            {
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
            target += demand.bytes(resident) as u64;
        }
        (target, (wake != Duration::MAX).then_some(wake))
    }

    /// Lower the largest allocation first, with the digest as a stable tie
    /// breaker. Once a preview is available, a 16:9 screenshot costs only its
    /// true pixel footprint, including overlapping texture band borders.
    /// Report pressure only if the scheduled levels still need to shrink
    /// after replacing provisional square estimates with first previews.
    fn fit(
        &mut self,
        loaded: &HashMap<CanvasAssetDigest, CanvasResident>,
        sheets: usize,
        target: u64,
    ) -> bool {
        let mut bytes = target + sheets as u64;
        if bytes <= Self::WORKING as u64 {
            return false;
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
                return false;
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
        true
    }

    /// Return the non-page reservation and whether pages should yield.
    pub fn resolve(
        &mut self,
        loaded: &mut HashMap<CanvasAssetDigest, CanvasResident>,
        tick: u64,
        sheets: usize,
        target: u64,
    ) -> (usize, bool) {
        let pressure = self.fit(loaded, sheets, target);
        // The page pool is charged separately as new thumbnails arrive.
        let mut visible_bytes = 0;
        let mut active = sheets;
        let mut largest = 0;
        for (key, demand) in &mut self.visible {
            let resident = loaded.get_mut(key);
            visible_bytes += demand.reserved_bytes(resident.as_deref());
            let bytes = resident.map_or(0, |image| {
                image.seen = tick;
                image.bytes
            });
            active += bytes;
            largest = largest.max(bytes);
        }
        let peak = sheets + visible_bytes;
        // If the whole visible set fits even while replacing its largest
        // resident, no image needs to yield resolution to a neighbor.
        if peak <= Self::WORKING && peak + largest <= CanvasTextures::BUDGET {
            return (visible_bytes, pressure);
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
                    visible_bytes -= old.bytes.max(wanted);
                    demand.side = demand.side.min(CanvasAssets::MAX_CACHED_SIDE);
                    visible_bytes += demand.reserved_bytes(Some(old));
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
        // Let idle pages yield both to retained detail after a zoom-out
        // and to the temporary overlap of a resident and its replacement.
        (visible_bytes, pressure || peak > Self::WORKING || shrinking)
    }
}

#[test]
fn idle_pages_yield_only_when_the_replacement_needs_their_space() {
    use super::canvas_texture_band::CanvasTextureBand;

    // A 2048px square sharpens to 4096px. Its neighbor is already at
    // 2048px or also needs an upgrade. Both steady states fit. Only the
    // larger page pool blocks staging alongside the old resolution.
    for (mib, yield_pages, neighbor) in [
        (28, false, 2048),
        (36, true, 2048),
        (28, false, 1024),
        (36, true, 1024),
    ] {
        let mut plan = CanvasTexturePlan::default();
        let mut loaded = HashMap::new();
        for side in [4096, 2048] {
            let key: CanvasAssetDigest = format!("{side:064x}").parse().unwrap();
            let current = if side == 4096 { 2048 } else { neighbor };
            let mut resident = CanvasResident::new(current, [current as usize; 2], Some([side; 2]));
            resident.bytes = CanvasTextureBand::bytes(resident.size);
            loaded.insert(key, resident);
            plan.visible.insert(
                key,
                CanvasTextureDemand {
                    side,
                    display: [f64::from(side); 2],
                    raster_size: Some([side; 2]),
                    queued_pastes: 0,
                    svg: false,
                    shrink: false,
                    wait: false,
                    failed: false,
                    smallest: side,
                    smallest_delay: Duration::ZERO,
                    settled: side,
                    delay: Duration::ZERO,
                },
            );
        }
        let sheets = mib * 1024 * 1024;
        let (target, _) = plan.target(&loaded);
        assert!(target as usize + sheets <= CanvasTexturePlan::WORKING);
        let (reserved, retire) = plan.resolve(&mut loaded, 1, sheets, target);
        assert_eq!(retire, yield_pages, "{mib} MiB of idle pages");
        if yield_pages {
            // Keep the larger resident during the shrink. Reserve the
            // neighbor's requested size even while its upgrade is paused.
            assert_eq!(reserved, 2 * CanvasTextureBand::bytes([2048; 2]));
        } else {
            assert_eq!(reserved, target as usize);
        }
        for (key, image) in loaded {
            let demand = &plan.visible[&key];
            if !yield_pages {
                assert!(!demand.wait && !demand.shrink);
                assert_eq!(Some([demand.side; 2]), image.original);
            } else if image.original == Some([4096; 2]) {
                // If every page is still visible the fallback plan is
                // used. Stage only the image that needs more detail.
                assert!(demand.shrink && !demand.wait);
                assert!(demand.side <= CanvasAssets::MAX_CACHED_SIDE);
            } else {
                assert!(demand.wait && !demand.shrink);
                assert_eq!(demand.side, 2048);
            }
        }
    }
}

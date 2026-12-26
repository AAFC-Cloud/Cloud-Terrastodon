use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use cloud_terrastodon_excalidraw::CanvasAsset;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasRaster;
use std::time::Duration;

/// Per-source resolution requested by all visible panes in one portal pass.
/// A small stationary pane must not request another pane's moving detail.
pub(super) struct CanvasTextureDemand {
    pub side: u32,
    pub display: [f64; 2],
    pub raster_size: Option<[u32; 2]>,
    pub queued_pastes: usize,
    pub svg: bool,
    pub shrink: bool,
    pub wait: bool,
    pub failed: bool,
    pub smallest: u32,
    pub smallest_delay: Duration,
    pub settled: u32,
    pub delay: Duration,
}

impl CanvasTextureDemand {
    pub fn new(asset: &CanvasAsset) -> Self {
        Self {
            side: 0,
            display: [0.; 2],
            svg: asset.is_svg(),
            queued_pastes: 0,
            raster_size: asset.raster_size.filter(|size| !size.contains(&0)),
            shrink: false,
            wait: false,
            failed: false,
            smallest: u32::MAX,
            smallest_delay: Duration::MAX,
            settled: 0,
            delay: Duration::MAX,
        }
    }

    /// Page sizing only. A missing or outdated hint must never change a
    /// requested decode level, the pressure budget or the image contents.
    pub fn thumbnail_side(&self) -> u32 {
        self.raster_size.map_or(self.side, |[w, h]| {
            w.max(h).min(self.side).next_power_of_two()
        })
    }

    pub fn include(&mut self, side: u32, display: [f64; 2], delay: Duration) {
        if side > self.side {
            self.side = side;
            self.display = display;
        }
        if side < self.smallest {
            self.smallest = side;
            self.smallest_delay = delay;
        } else if side == self.smallest {
            self.smallest_delay = self.smallest_delay.min(delay);
        }
        if delay.is_zero() {
            self.settled = self.settled.max(side);
        } else {
            self.delay = self.delay.min(delay);
        }
    }

    /// An additional filtered level is useful only if the primary is
    /// more than twice the smallest requested display size.
    pub fn needs_overview(&self, primary: &CanvasResident) -> bool {
        self.smallest <= CanvasAssets::MAX_CACHED_SIDE
            && primary
                .size
                .iter()
                .any(|&n| n > (self.smallest * 2) as usize)
    }

    /// A sharper level can remain visible after zooming out. Reserve
    /// enough for either it or the fitted replacement. A packed level
    /// has no dedicated bytes because its page owns the entire allocation.
    pub fn reserved_bytes(&self, resident: Option<&CanvasResident>) -> usize {
        self.bytes(resident).max(resident.map_or(0, |r| r.bytes))
    }

    pub fn bytes(&self, resident: Option<&CanvasResident>) -> usize {
        if self.failed {
            return resident.map_or(0, |r| r.bytes);
        }
        // The planner already reserved every live thumbnail sheet.
        if resident.is_some_and(|r| r.sheet.is_some() && r.sufficient(self.side, false)) {
            return 0;
        }
        let original = resident.and_then(|image| image.original);
        let size = original.map_or([self.side; 2], |source| {
            CanvasRaster::dimensions(source, self.side)
        });
        CanvasTextureBand::bytes(size.map(|n| n as usize))
    }
}

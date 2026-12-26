use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasRaster;
use std::time::Duration;

/// Per-source resolution requested by all visible panes in one portal pass.
/// A small stationary pane must not request another pane's moving detail.
pub(super) struct CanvasTextureDemand {
    pub side: u32,
    pub display: [f64; 2],
    pub ordinal: usize,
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
    pub fn new(svg: bool, ordinal: usize) -> Self {
        Self {
            ordinal,
            side: 0,
            display: [0.; 2],
            svg,
            shrink: false,
            wait: false,
            failed: false,
            smallest: u32::MAX,
            smallest_delay: Duration::MAX,
            settled: 0,
            delay: Duration::MAX,
        }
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

use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use cloud_terrastodon_excalidraw::CanvasRaster;
use std::time::Duration;

/// Per-source resolution requested by all visible panes in one portal pass.
/// A small stationary pane must not request another pane's moving detail.
pub(super) struct CanvasTextureDemand {
    pub side: u32,
    pub svg: bool,
    pub shrink: bool,
    pub wait: bool,
    pub failed: bool,
    pub settled: u32,
    pub delay: Duration,
}

impl CanvasTextureDemand {
    pub fn new(svg: bool) -> Self {
        Self {
            side: 0,
            svg,
            shrink: false,
            wait: false,
            failed: false,
            settled: 0,
            delay: Duration::MAX,
        }
    }

    pub fn include(&mut self, side: u32, delay: Duration) {
        self.side = self.side.max(side);
        if delay.is_zero() {
            self.settled = self.settled.max(side);
        } else {
            self.delay = self.delay.min(delay);
        }
    }

    pub fn bytes(&self, resident: Option<&CanvasResident>) -> usize {
        if self.failed {
            return resident.map_or(0, |r| r.bytes);
        }
        let original = resident.and_then(|image| image.original);
        let size = original.map_or([self.side; 2], |source| {
            CanvasRaster::dimensions(source, self.side)
        });
        CanvasTextureBand::bytes(size.map(|n| n as usize))
    }
}

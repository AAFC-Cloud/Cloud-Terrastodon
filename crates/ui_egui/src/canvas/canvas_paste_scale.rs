use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasViewport;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// Physical pixels per world unit. Shared by all image jobs for one drawing.
/// A scale hint never publishes pixels or changes a gesture's placement.
pub(super) struct CanvasPasteScale(AtomicU64);

impl Default for CanvasPasteScale {
    fn default() -> Self {
        Self(AtomicU64::new(1_f64.to_bits()))
    }
}

impl CanvasPasteScale {
    pub fn observe(&self, view: CanvasViewport, pixels_per_point: f32) {
        let scale = view.zoom * f64::from(pixels_per_point);
        self.0.store(scale.to_bits(), Ordering::Relaxed);
    }

    /// Prefer the next level above the requested display size. Halve
    /// the longest side each time free preview memory halves, keeping
    /// room for feedback while durable writes catch up.
    pub fn side(&self, longest: f64, available: usize) -> u32 {
        let display = longest * f64::from_bits(self.0.load(Ordering::Relaxed));
        let free = available as f64 / CanvasTextures::PER_FRAME as f64;
        let limit = f64::from(CanvasRaster::PASTE_SIDE) * free;
        (display.min(limit).ceil().max(1.) as u32).next_power_of_two()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paste_queues_fit_in_one_upload_budget() {
        let scale = CanvasPasteScale::default();
        let mut available = CanvasTextures::PER_FRAME;
        assert_eq!(scale.side(768., available), CanvasRaster::PASTE_SIDE);
        assert_eq!(scale.side(21.5, available), 32);
        assert_eq!(scale.side(0.5, available), 1);
        scale.observe(CanvasViewport::default(), 2.);
        assert_eq!(scale.side(21.5, available), 64);
        for _ in 0..1024 {
            let side = scale.side(768., available);
            let [width, height] = CanvasRaster::dimensions([3840, 2160], side);
            let bytes = (width * height * 4) as usize;
            assert!(
                bytes > 0 && bytes <= available,
                "{bytes} beyond {available}"
            );
            available -= bytes;
        }
    }
}

use super::canvas_resident::CanvasResident;
use super::canvas_texture_band::CanvasTextureBand;
use cloud_terrastodon_excalidraw::CanvasImageLevel;
use eframe::egui::ColorImage;
use std::collections::VecDeque;

/// Workers prepare contiguous rows that egui can upload without pixel
/// conversion or splitting on the render thread. Finished parts stay hidden
/// until the whole level can replace the previous one in a single frame.
pub(super) struct CanvasTexture {
    pub remaining: VecDeque<ColorImage>,
    pub resident: CanvasResident,
}

impl From<CanvasImageLevel> for CanvasTexture {
    fn from(level: CanvasImageLevel) -> Self {
        let size = level.pixels.size().map(|n| n as usize);
        let stride = size[0] * 4;
        let remaining = CanvasTextureBand::split(size)
            .map(|band| {
                let rows = band.sampled;
                let bytes = &level.pixels.bytes()[rows.start * stride..rows.end * stride];
                ColorImage::from_rgba_unmultiplied([size[0], rows.len()], bytes)
            })
            .collect();
        Self {
            remaining,
            resident: CanvasResident::new(level.side, size, level.original),
        }
    }
}

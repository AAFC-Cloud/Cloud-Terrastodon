use cloud_terrastodon_excalidraw::CanvasImageLevel;
use eframe::egui::ColorImage;

/// A worker's final upload data. No pixel conversion on the render thread.
pub(super) struct CanvasTexture {
    pub pixels: ColorImage,
    pub side: u32,
    pub decoded: bool,
}

impl From<CanvasImageLevel> for CanvasTexture {
    fn from(level: CanvasImageLevel) -> Self {
        Self {
            pixels: ColorImage::from_rgba_unmultiplied(
                level.pixels.size().map(|n| n as usize),
                level.pixels.bytes(),
            ),
            side: level.side,
            decoded: level.decoded_source,
        }
    }
}

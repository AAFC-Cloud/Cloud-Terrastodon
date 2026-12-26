use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasImageInput;
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasRect;
use eframe::egui::Color32;
use eframe::egui::ColorImage;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextureHandle;
use eframe::egui::pos2;
use tokio::sync::Semaphore;
use tokio::sync::SemaphorePermit;

/// A delayed first paste must not accumulate the rest of a batch's previews
/// indefinitely. Allow one frame of provisional pixels across all editors.
/// Only speculative feedback can be skipped. Durable writes continue in order.
static PREVIEWS: Semaphore = Semaphore::const_new(CanvasTextures::PER_FRAME);

pub(super) struct CanvasPastePreview {
    bounds: CanvasRect,
    pixels: Option<ColorImage>,
    pub texture: Option<TextureHandle>,
    _reservation: SemaphorePermit<'static>,
}

impl CanvasPastePreview {
    /// Prefer the next level above the requested display size. Halve
    /// the longest side each time free preview memory halves, keeping
    /// room for feedback while durable writes catch up.
    fn side(display: f64, available: usize) -> u32 {
        let free = available as f64 / CanvasTextures::PER_FRAME as f64;
        let limit = f64::from(CanvasRaster::PASTE_SIDE) * free;
        (display.min(limit).ceil().max(1.) as u32).next_power_of_two()
    }

    pub fn prepare(bounds: CanvasRect, scale: f64, input: &CanvasImageInput) -> Option<Self> {
        let display = bounds.width.max(bounds.height) * scale;
        let side = Self::side(display, PREVIEWS.available_permits());
        let [w, h] = CanvasRaster::dimensions(input.size(), side);
        // Reserve before sampling. If a competing worker claimed the
        // remaining bytes, let the durable level provide the first paint.
        let reservation = PREVIEWS.try_acquire_many(w * h * 4).ok()?;
        let raster = input.preview(side);
        let pixels =
            ColorImage::from_rgba_unmultiplied(raster.size().map(|n| n as usize), raster.bytes());
        Some(Self {
            bounds,
            pixels: Some(pixels),
            texture: None,
            _reservation: reservation,
        })
    }

    pub fn paint(&mut self, surface: &CanvasPainter, textures: &mut CanvasTextures) {
        if !surface.view.bounds().intersects(self.bounds) {
            return;
        }
        if self.texture.is_none() {
            self.texture = textures.upload_preview(surface.paint.ctx(), &mut self.pixels);
        }
        if let Some(texture) = &self.texture {
            let area = surface.rect(self.bounds);
            surface.paint.image(
                texture.id(),
                area,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            surface
                .paint
                .rect_stroke(area, 2, Stroke::new(1., ACCENT), StrokeKind::Outside);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paste_queues_fit_in_one_upload_budget() {
        let mut available = CanvasTextures::PER_FRAME;
        assert_eq!(
            CanvasPastePreview::side(768., available),
            CanvasRaster::PASTE_SIDE
        );
        assert_eq!(CanvasPastePreview::side(21.5, available), 32);
        assert_eq!(CanvasPastePreview::side(0.5, available), 1);
        for _ in 0..1024 {
            let side = CanvasPastePreview::side(768., available);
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

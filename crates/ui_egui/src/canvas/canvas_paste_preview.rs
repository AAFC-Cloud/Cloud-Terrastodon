use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_paste_scale::CanvasPasteScale;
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
    pub fn prepare(
        bounds: CanvasRect,
        scale: &CanvasPasteScale,
        input: &CanvasImageInput,
    ) -> Option<Self> {
        let side = scale.side(
            bounds.width.max(bounds.height),
            PREVIEWS.available_permits(),
        );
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

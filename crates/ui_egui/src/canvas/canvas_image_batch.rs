use eframe::egui::Color32;
use eframe::egui::Mesh;
use eframe::egui::Painter;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::TextureId;

/// One ordered run of image quads in a single clipped drawing. Construct
/// their mesh directly instead of allocating a shape and locking egui for
/// every placement. Any intervening shape ends the run, even on the same
/// texture, because translucent elements depend on their stacking order.
pub(super) struct CanvasImageBatch<'a> {
    pub painter: &'a Painter,
    pending: Option<Mesh>,
}

impl<'a> CanvasImageBatch<'a> {
    pub fn new(painter: &'a Painter) -> Self {
        Self {
            painter,
            pending: None,
        }
    }

    pub fn add(&mut self, texture: TextureId, rect: Rect, uv: Rect, color: Color32) {
        if !self.painter.clip_rect().intersects(rect) {
            return;
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|m| m.texture_id != texture)
        {
            self.flush();
        }
        let mesh = self
            .pending
            .get_or_insert_with(|| Mesh::with_texture(texture));
        mesh.add_rect_with_uv(rect, uv, color);
    }

    pub fn flush(&mut self) {
        if let Some(mesh) = self.pending.take() {
            self.painter.add(Shape::mesh(mesh));
        }
    }
}

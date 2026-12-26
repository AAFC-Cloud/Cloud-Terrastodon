use eframe::egui::Color32;
use eframe::egui::Mesh;
use eframe::egui::Painter;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::TextureId;
use eframe::egui::emath::Rot2;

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
        if self.painter.clip_rect().intersects(rect) {
            self.mesh(texture).add_rect_with_uv(rect, uv, color);
        }
    }

    /// The first view of a contact sheet can contain more placeholders
    /// than images. Keep runs of them in order on egui's white texel.
    pub fn placeholder(&mut self, rect: Rect, angle: f32, color: Color32) {
        if angle == 0. {
            if self.painter.clip_rect().intersects(rect) {
                self.mesh(TextureId::default())
                    .add_colored_rect(rect, color);
            }
        } else {
            // The rotated bounds were checked in world coordinates. A
            // corner may still be visible outside the unrotated rectangle.
            self.flush();
            let mut mesh = Mesh::default();
            mesh.add_colored_rect(rect, color);
            mesh.rotate(Rot2::from_angle(angle), rect.center());
            self.painter.add(Shape::mesh(mesh));
        }
    }

    fn mesh(&mut self, texture: TextureId) -> &mut Mesh {
        if self
            .pending
            .as_ref()
            .is_some_and(|m| m.texture_id != texture)
        {
            self.flush();
        }
        self.pending
            .get_or_insert_with(|| Mesh::with_texture(texture))
    }

    pub fn flush(&mut self) {
        if let Some(mesh) = self.pending.take() {
            self.painter.add(Shape::mesh(mesh));
        }
    }
}

use super::canvas_texture_band::CanvasTextureBand;
use eframe::egui::Color32;
use eframe::egui::Mesh;
use eframe::egui::Painter;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::TextureHandle;
use eframe::egui::emath::Rot2;

/// One complete image level as seen by the painter. Partial uploads belong
/// to the request until the whole level can replace the existing preview.
pub(super) struct CanvasResident {
    pub side: u32,
    pub seen: u64,
    /// Keep a useful zoom level across an upgrade, skipping intermediate
    /// previews that were never the right size for a visible pane.
    pub matched: bool,
    pub size: [usize; 2],
    pub original: Option<[u32; 2]>,
    pub bytes: usize,
    pub handles: Vec<TextureHandle>,
}

impl CanvasResident {
    pub fn new(side: u32, size: [usize; 2], original: Option<[u32; 2]>) -> Self {
        Self {
            side,
            seen: 0,
            matched: false,
            size,
            original,
            bytes: 0,
            handles: Vec::new(),
        }
    }

    pub fn sufficient(&self, requested: u32, pressure: bool) -> bool {
        let native = self
            .original
            .is_some_and(|size| size.map(|n| n as usize) == self.size);
        (native || self.side >= requested)
            && (self.side == requested
                || !pressure
                || self.size.iter().all(|&length| length <= requested as usize))
    }

    pub fn push(&mut self, handle: TextureHandle) {
        self.bytes += handle.byte_size();
        self.handles.push(handle);
    }

    /// Every part uses the same rotation center, including after a crop.
    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        uv: [[f64; 2]; 2],
        angle: f64,
        opacity: f64,
    ) {
        let color = Color32::from_white_alpha((opacity * 255.) as u8);
        // The fitted view commonly contains hundreds of whole, unrotated
        // thumbnails. They need neither band projection nor a rotation.
        if let [handle] = self.handles.as_slice()
            && angle == 0.
            && uv == [[0., 0.], [1., 1.]]
        {
            if painter.clip_rect().intersects(rect) {
                let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
                painter.image(handle.id(), rect, whole, color);
            }
            return;
        }
        let rotation = Rot2::from_angle(angle as f32);
        for (band, handle) in CanvasTextureBand::split(self.size).zip(&self.handles) {
            let Some((area, sample)) = band.project(rect, uv) else {
                continue;
            };
            if angle == 0. && !painter.clip_rect().intersects(area) {
                continue;
            }
            let mut mesh = Mesh::with_texture(handle.id());
            mesh.add_rect_with_uv(area, sample, color);
            if angle != 0. {
                mesh.rotate(rotation, rect.center());
            }
            painter.add(Shape::mesh(mesh));
        }
    }
}

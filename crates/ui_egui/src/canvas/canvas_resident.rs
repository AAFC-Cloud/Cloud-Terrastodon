use super::canvas_image_batch::CanvasImageBatch;
use super::canvas_texture_band::CanvasTextureBand;
use eframe::egui::Color32;
use eframe::egui::Mesh;
use eframe::egui::Painter;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::TextureHandle;
use eframe::egui::emath::Rot2;
use std::sync::Arc;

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
    /// Holding this rectangle reserves the slot until the last pane is done.
    /// The sheet pays for its pixels once. A packed level has zero own bytes.
    pub sheet: Option<Arc<Rect>>,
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
            sheet: None,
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

    pub fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        uv: [[f64; 2]; 2],
        angle: f64,
        opacity: f64,
    ) {
        let mut batch = CanvasImageBatch::new(painter);
        self.paint_into(&mut batch, rect, uv, angle, opacity);
        batch.flush();
    }

    /// Every part uses the same rotation center, including after a crop.
    pub fn paint_into(
        &self,
        batch: &mut CanvasImageBatch<'_>,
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
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
            batch.add(
                handle.id(),
                rect,
                self.sheet.as_deref().copied().unwrap_or(whole),
                color,
            );
            return;
        }
        batch.flush();
        let painter = batch.painter;
        let rotation = Rot2::from_angle(angle as f32);
        for (band, handle) in CanvasTextureBand::split(self.size).zip(&self.handles) {
            let Some((area, sample)) = band.project(rect, uv) else {
                continue;
            };
            if angle == 0. && !painter.clip_rect().intersects(area) {
                continue;
            }
            let sample = if let Some(sheet) = &self.sheet {
                // Retain the original UV order for either reflection.
                Rect::from_min_max(
                    sheet.lerp_inside(sample.min.to_vec2()),
                    sheet.lerp_inside(sample.max.to_vec2()),
                )
            } else {
                sample
            };
            let mut mesh = Mesh::with_texture(handle.id());
            mesh.add_rect_with_uv(area, sample, color);
            if angle != 0. {
                mesh.rotate(rotation, rect.center());
            }
            painter.add(Shape::mesh(mesh));
        }
    }
}

#[test]
fn a_whole_image_keeps_the_same_clipped_coordinates_uv_and_alpha_as_its_band() {
    use eframe::egui::ColorImage;
    use eframe::egui::Context;
    use eframe::egui::TextureOptions;
    use eframe::egui::pos2;
    use eframe::egui::vec2;

    let ctx = Context::default();
    let mut image = CanvasResident::new(16, [16, 8], Some([16, 8]));
    let texture = ctx.load_texture(
        "whole-image",
        ColorImage::filled(image.size, Color32::WHITE),
        TextureOptions::LINEAR,
    );
    let id = texture.id();
    image.push(texture);
    let rect = Rect::from_min_size(pos2(8.5, 16.25), vec2(160., 80.));
    let clip = Rect::from_min_size(pos2(20., 24.), vec2(96., 48.));
    let uv = [[0., 0.], [1., 1.]];
    let band = CanvasTextureBand::split(image.size).next().unwrap();
    let (area, samples) = band.project(rect, uv).unwrap();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let painter = ui.painter().with_clip_rect(clip);
        image.paint(&painter, rect, uv, 0., 0.5);
        image.paint(&painter, rect.translate(vec2(400., 0.)), uv, 0., 0.5);
    });
    output.textures_delta.clear();
    let parts = output
        .shapes
        .iter()
        .filter_map(|part| match &part.shape {
            Shape::Mesh(mesh) if mesh.texture_id == id => Some((part.clip_rect, mesh)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(parts.len(), 1);
    let (region, mesh) = parts[0];
    assert_eq!(region, clip);
    assert_eq!(mesh.calc_bounds(), area);
    assert_eq!(mesh.vertices.len(), 4);
    for vertex in &mesh.vertices {
        assert_eq!(vertex.color, Color32::from_white_alpha(127));
        let corner = area.lerp_inside(vertex.uv.to_vec2());
        assert_eq!(vertex.pos, corner);
        assert!(samples.contains(vertex.uv));
    }
}

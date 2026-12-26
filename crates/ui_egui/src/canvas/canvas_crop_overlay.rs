use super::canvas_crop_handle::CanvasCropHandle;
use super::canvas_editor::CanvasEditor;
use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_painter::INK;
use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasImageCrop;
use cloud_terrastodon_excalidraw::CanvasRect;
use eframe::egui::Color32;
use eframe::egui::Shape;
use eframe::egui::Stroke;

impl CanvasEditor {
    /// Draw only the four outside strips. Repainting the center at low
    /// opacity would change the appearance of translucent source pixels.
    pub fn crop_overlay(&self, surface: &CanvasPainter, textures: &CanvasTextures) {
        let Some((mode, item)) = self.crop.as_ref().zip(self.doc.selected()) else {
            return;
        };
        let preview = self
            .gesture
            .as_ref()
            .and_then(|g| g.preview(&self.doc, item));
        let item = preview.as_ref().unwrap_or(item);
        let painter = &surface.paint;
        if let Some(size) = mode.source
            && let Some(level) = textures.resident(&mode.digest)
        {
            let [w, h] = size.map(f64::from);
            let crop = CanvasImageCrop::pixels(item, size);
            let [x, y] = [crop.x, crop.y];
            let [r, b] = crop.end();
            for (a, z) in [
                ([0., 0.], [w, y]),
                ([0., b], [w, h]),
                ([0., y], [x, b]),
                ([r, y], [w, b]),
            ] {
                if a[0] >= z[0] || a[1] >= z[1] {
                    continue;
                }
                let action = CanvasAction::Crop {
                    bounds: CanvasRect::between(a, z),
                };
                if let Ok(strip) = CanvasImageCrop::resolve(item, size, &action) {
                    let section = strip.preview(item);
                    let rect = surface.rect(section.bounds);
                    if rect.is_finite() {
                        level.paint(painter, rect, section.uv, item.angle, item.opacity * 0.24);
                    }
                }
            }
        }
        let pos = |u: f64, v: f64| {
            let b = item.bounds;
            surface.pos(item.rotate([b.x + b.width * u, b.y + b.height * v], false))
        };
        let border = vec![pos(0., 0.), pos(1., 0.), pos(1., 1.), pos(0., 1.)];
        painter.add(Shape::closed_line(
            border.clone(),
            Stroke::new(3., Color32::WHITE),
        ));
        painter.add(Shape::closed_line(border, Stroke::new(1.5, ACCENT)));
        let short_side = item.bounds.width.min(item.bounds.height) * surface.view.zoom;
        if short_side >= 64. {
            for t in [1. / 3., 2. / 3.] {
                for line in [[pos(0., t), pos(1., t)], [pos(t, 0.), pos(t, 1.)]] {
                    painter.line_segment(line, Stroke::new(2., Color32::from_black_alpha(64)));
                    painter.line_segment(line, Stroke::new(1., Color32::from_white_alpha(205)));
                }
            }
        }
        for edge in CanvasCropHandle::EDGES {
            let at = surface.pos(edge.point(item));
            painter.circle(
                at,
                (short_side * 0.1).clamp(2., 5.) as f32,
                Color32::WHITE,
                Stroke::new(1.8, INK),
            );
        }
    }
}

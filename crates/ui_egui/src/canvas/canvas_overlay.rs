use super::canvas_editor::CanvasEditor;
use super::canvas_gesture::CanvasGesture;
use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_painter::INK;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::interpolated_path;
use eframe::egui::Color32;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Vec2;

impl CanvasEditor {
    pub fn overlay(&self, surface: &CanvasPainter, pointer: Option<Pos2>) {
        let painter = &surface.paint;
        let border = Stroke::new(1.25, ACCENT);
        let draw = Stroke::new((2. * surface.view.zoom as f32).clamp(1., 18.), INK);
        let handle = |p: Pos2| {
            painter.rect(
                Rect::from_center_size(p, Vec2::splat(8.)),
                2,
                Color32::WHITE,
                border,
                StrokeKind::Middle,
            );
        };
        let path = |points: &[[f64; 2]], rounded| {
            if points.len() < 2 {
                return;
            }
            let interpolated = interpolated_path(points, rounded);
            painter.add(Shape::line(
                interpolated.iter().map(|&p| surface.pos(p)).collect(),
                draw,
            ));
        };
        let mut draft = self.path.clone();
        match &self.gesture {
            Some(CanvasGesture::Draw { kind, start, end }) if kind.is_path() => {
                if draft.is_empty() {
                    draft.push(*start);
                }
                draft.push(*end);
            }
            Some(CanvasGesture::Draw { kind, start, end }) => surface.shape(
                *kind,
                surface.rect(CanvasRect::between(*start, *end)),
                0.,
                true,
                Color32::TRANSPARENT,
                draw,
            ),
            Some(CanvasGesture::Pencil(points)) => path(points, false),
            Some(CanvasGesture::Box { start, end, .. }) => {
                painter.rect(
                    surface.rect(CanvasRect::between(*start, *end)),
                    0,
                    ACCENT.gamma_multiply(0.09),
                    border,
                    StrokeKind::Inside,
                );
            }
            _ if !draft.is_empty() => {
                if let Some(p) = pointer {
                    draft.push(surface.world(p));
                }
            }
            _ => {}
        }
        if !draft.is_empty() {
            path(&draft, self.curved);
            for &p in &self.path {
                painter.circle(surface.pos(p), 3.5, Color32::WHITE, border);
            }
        }
        if self.doc.selection.is_empty() || !self.path.is_empty() {
            return;
        }
        if let Some(item) = self.doc.selected() {
            let preview = self
                .gesture
                .as_ref()
                .and_then(|g| g.preview(&self.doc, item));
            let item = preview.as_ref().unwrap_or(item);
            if item.kind.is_path() {
                if item.points.len() < 80 && item.angle == 0. {
                    for &p in &item.points {
                        painter.circle(surface.pos(p), 4., Color32::WHITE, border);
                    }
                } else {
                    painter.rect_stroke(
                        surface.rect(item.visible_bounds()),
                        2,
                        border,
                        StrokeKind::Outside,
                    );
                }
                return;
            }
            if item.angle != 0. {
                painter.rect_stroke(
                    surface.rect(item.visible_bounds()).expand(2.),
                    2,
                    border,
                    StrokeKind::Outside,
                );
                return;
            }
            let rect = surface.rect(item.bounds);
            painter.rect_stroke(rect.expand(2.), 2, border, StrokeKind::Outside);
            for p in [
                rect.left_top(),
                rect.right_top(),
                rect.left_bottom(),
                rect.right_bottom(),
            ] {
                handle(p);
            }
        } else if let Some(mut bounds) = self.doc.drawing().selected_bounds(&self.doc.selection) {
            if let Some(CanvasGesture::Move { delta, .. }) = &self.gesture {
                bounds = bounds.translated(*delta);
            }
            painter.rect_stroke(
                surface.rect(bounds).expand(4.),
                2,
                border,
                StrokeKind::Outside,
            );
        }
    }
}

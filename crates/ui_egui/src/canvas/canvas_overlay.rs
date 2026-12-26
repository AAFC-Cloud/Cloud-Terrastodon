use super::canvas_editor::CanvasEditor;
use super::canvas_gesture::CanvasGesture;
use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_painter::INK;
use super::canvas_painter::paint_arrowhead;
use super::canvas_resize_handle::CanvasResizeHandle;
use super::canvas_tool::CanvasTool;
use cloud_terrastodon_excalidraw::CanvasArrowheadShape;
use cloud_terrastodon_excalidraw::CanvasBinding;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::ExcalidrawArrowhead;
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
        if let Some(CanvasGesture::Branch { preview, .. }) = &self.gesture {
            for child in preview
                .drawing()
                .elements
                .iter()
                .skip(self.doc.drawing().elements.len())
                .filter(|e| e.kind.is_shape())
            {
                surface.shape(
                    child.kind,
                    surface.rect(child.bounds).expand(4.),
                    0.,
                    child.rounded,
                    ACCENT.gamma_multiply(0.06),
                    border,
                );
            }
            return;
        }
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
        let highlight = |binding: &CanvasBinding| {
            if let Some(target) = self.doc.drawing().element(&binding.element_id) {
                surface.shape(
                    target.kind,
                    surface.rect(target.bounds).expand(4.),
                    target.angle as f32,
                    target.rounded,
                    ACCENT.gamma_multiply(0.07),
                    Stroke::new(2., ACCENT.gamma_multiply(0.7)),
                );
            }
        };
        let path = |points: &[[f64; 2]], rounded, arrow| {
            if points.len() < 2 {
                return;
            }
            let interpolated = interpolated_path(points, rounded);
            painter.add(Shape::line(
                interpolated.iter().map(|&p| surface.pos(p)).collect(),
                draw,
            ));
            if arrow {
                for head in CanvasArrowheadShape::along(
                    points,
                    &interpolated,
                    2.,
                    rounded,
                    [None, Some(ExcalidrawArrowhead::Arrow)],
                ) {
                    paint_arrowhead(painter, &head, |p| surface.pos(p), draw, Color32::WHITE);
                }
            }
        };
        let mut draft = self.path.clone();
        match &self.gesture {
            Some(CanvasGesture::Draw {
                kind, start, end, ..
            }) if kind.is_path() => {
                if draft.is_empty() {
                    draft.push(*start);
                }
                draft.push(*end);
            }
            Some(CanvasGesture::Draw {
                kind,
                start,
                end,
                centered,
            }) => surface.shape(
                *kind,
                surface.rect(CanvasGesture::shape_bounds(*start, *end, *centered)),
                0.,
                true,
                Color32::TRANSPARENT,
                draw,
            ),
            Some(CanvasGesture::Pencil(points)) => path(points, false, false),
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
            let arrow = self.tool == CanvasTool::Draw(CanvasElementKind::Arrow);
            if arrow
                && painter
                    .ctx()
                    .input(|i| !i.modifiers.command && !i.modifiers.ctrl)
            {
                let bindings = self
                    .doc
                    .drawing()
                    .snap_arrow(&mut draft, surface.view.zoom, None);
                for binding in bindings.iter().flatten() {
                    highlight(binding);
                }
            }
            path(&draft, self.curved, arrow);
            for &p in draft.iter().take(self.path.len()) {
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
                if item.angle == 0. && !item.fixed_route {
                    if let Some(CanvasGesture::Vertex { index, .. }) = &self.gesture
                        && (*index == 0 || *index + 1 == item.points.len())
                        && let Some(binding) = &item.bindings[usize::from(*index != 0)]
                    {
                        highlight(binding);
                    }
                    let label = if item.kind == CanvasElementKind::Arrow {
                        self.doc.drawing().label_for(&item.id).map(|text| {
                            let bounds = self
                                .gesture
                                .as_ref()
                                .and_then(|gesture| gesture.preview(&self.doc, text))
                                .map_or(text.bounds, |text| text.bounds);
                            surface.rect(bounds).expand(6.)
                        })
                    } else {
                        None
                    };
                    let hover = |p: Pos2| {
                        self.tool == CanvasTool::Select
                            && self.gesture.is_none()
                            && !self.busy
                            && pointer.is_some_and(|pos| p.distance(pos) <= 7.)
                    };
                    // A label can sit directly on a handle. Keep its glyphs
                    // unobscured and reveal the active point on hover.
                    let covered = |p: Pos2, selected: bool| {
                        if !label.is_some_and(|rect| rect.contains(p)) {
                            return false;
                        }
                        if selected {
                            painter.circle_stroke(p, 7., Stroke::new(2.5, ACCENT));
                        } else if hover(p) {
                            painter.circle_stroke(p, 7., border);
                        }
                        true
                    };
                    if self.tool == CanvasTool::Select && self.gesture.is_none() && !self.busy {
                        for (_, p) in surface.midpoints(item) {
                            if covered(p, false) {
                                continue;
                            }
                            let hovered = hover(p);
                            let fill = if hovered {
                                ACCENT
                            } else {
                                Color32::from_rgb(213, 228, 255)
                            };
                            painter.circle(
                                p,
                                if hovered { 5. } else { 3.5 },
                                fill,
                                Stroke::new(1., ACCENT),
                            );
                        }
                    }
                    let active = match &self.gesture {
                        Some(CanvasGesture::Vertex { index, .. }) => Some(*index),
                        Some(CanvasGesture::Bend {
                            index, at: Some(_), ..
                        }) if preview.is_some() => Some(*index),
                        _ => self.active_bend().map(|(index, _)| index),
                    };
                    for (index, p) in surface.vertices(item) {
                        if covered(p, active == Some(index)) {
                            continue;
                        }
                        let bound = (index == 0 && item.bindings[0].is_some())
                            || (index + 1 == item.points.len() && item.bindings[1].is_some());
                        if active == Some(index) {
                            painter.circle(p, 6., ACCENT, Stroke::new(1.5, Color32::WHITE));
                            painter.circle_stroke(p, 7., border);
                        } else if bound {
                            painter.circle(p, 5., ACCENT, Stroke::new(1., Color32::WHITE));
                        } else {
                            painter.circle(p, 4., Color32::WHITE, border);
                        }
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
            for corner in CanvasResizeHandle::ALL {
                handle(surface.pos(corner.point(item.bounds)));
            }
        } else {
            let bounds = match &self.gesture {
                Some(CanvasGesture::Move { delta, bounds, .. }) => {
                    bounds.map(|bounds| bounds.translated(*delta))
                }
                _ => self.doc.drawing().selected_bounds(&self.doc.selection),
            };
            let Some(bounds) = bounds else { return };
            painter.rect_stroke(
                surface.rect(bounds).expand(4.),
                2,
                border,
                StrokeKind::Outside,
            );
        }
    }
}

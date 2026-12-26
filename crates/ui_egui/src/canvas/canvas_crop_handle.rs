use super::canvas_painter::CanvasPainter;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasElement;
use cloud_terrastodon_excalidraw::CanvasImageCrop;
use cloud_terrastodon_excalidraw::CanvasRect;
use eframe::egui::CursorIcon;
use eframe::egui::Modifiers;
use eframe::egui::Pos2;

/// Signs in the displayed image axes. A zero means that edge is
/// stationary on that axis. The center slides the image inside its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct CanvasCropHandle([i8; 2]);

impl CanvasCropHandle {
    const BODY: Self = Self([0, 0]);
    pub const EDGES: [Self; 8] = [
        Self([-1, -1]),
        Self([1, -1]),
        Self([1, 1]),
        Self([-1, 1]),
        Self([-1, 0]),
        Self([0, -1]),
        Self([1, 0]),
        Self([0, 1]),
    ];

    pub fn point(self, item: &CanvasElement) -> [f64; 2] {
        let b = item.bounds;
        let [cx, cy] = b.center();
        let [sx, sy] = self.0.map(f64::from);
        item.rotate([cx + sx * b.width * 0.5, cy + sy * b.height * 0.5], false)
    }

    pub fn at(surface: &CanvasPainter, item: &CanvasElement, pos: Pos2) -> Option<Self> {
        let b = item.bounds;
        let tiny = b.width.min(b.height) * surface.view.zoom;
        let radius = (tiny * 0.22).clamp(3., 9.) as f32;
        Self::EDGES
            .into_iter()
            .map(|edge| (edge, surface.pos(edge.point(item)).distance(pos)))
            .filter(|(_, distance)| *distance <= radius)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(edge, _)| edge)
            .or_else(|| {
                b.contains(item.rotate(surface.world(pos), true))
                    .then_some(Self::BODY)
            })
    }

    pub fn cursor(self, item: &CanvasElement) -> CursorIcon {
        if self == Self::BODY {
            return CursorIcon::Grab;
        }
        let [sx, sy] = self.0.map(f64::from);
        let angle = sy.atan2(sx) + item.angle;
        match ((angle.to_degrees() / 45.).round() as i32).rem_euclid(4) {
            0 => CursorIcon::ResizeHorizontal,
            1 => CursorIcon::ResizeNwSe,
            2 => CursorIcon::ResizeVertical,
            _ => CursorIcon::ResizeNeSw,
        }
    }

    fn axes(self, item: &CanvasElement) -> [f64; 2] {
        let [[u, v], [r, t]] = item.uv;
        [
            f64::from(self.0[0]) * (r - u).signum(),
            f64::from(self.0[1]) * (t - v).signum(),
        ]
    }

    /// A double click restores the grabbed sides, mirrored with Alt.
    pub fn restore(self, item: &CanvasElement, size: [u32; 2], both: bool) -> Option<CanvasAction> {
        if self == Self::BODY {
            return None;
        }
        let b = CanvasImageCrop::pixels(item, size);
        let [mut p, mut q] = [[b.x, b.y], b.end()];
        for (i, s) in self.axes(item).into_iter().enumerate() {
            if s < 0. || (s > 0. && both) {
                p[i] = 0.;
            }
            if s > 0. || (s < 0. && both) {
                q[i] = f64::from(size[i]);
            }
        }
        Some(CanvasAction::Crop {
            bounds: CanvasRect::between(p, q),
        })
    }

    /// All calculations start from the press, including after a change
    /// of modifiers. Work in original pixels so reversed axes, rotation
    /// and a nonuniform resize need no alternative cropping path.
    pub fn drag(
        self,
        item: &CanvasElement,
        size: [u32; 2],
        from: [f64; 2],
        to: [f64; 2],
        m: Modifiers,
    ) -> CanvasAction {
        let b = CanvasImageCrop::pixels(item, size);
        let world = [item.bounds.width, item.bounds.height];
        let source = size.map(f64::from);
        let p = [b.x, b.y];
        let extent = [b.width, b.height];
        let start = item.rotate(from, true);
        let end = item.rotate(to, true);
        let mut delta = [end[0] - start[0], end[1] - start[1]];
        if self == Self::BODY && m.shift {
            let shorter = usize::from(delta[0].abs() > delta[1].abs());
            delta[shorter] = 0.;
        }
        for (i, d) in delta.iter_mut().enumerate() {
            *d *= (item.uv[1][i] - item.uv[0][i]) * source[i] / world[i];
        }
        if self == Self::BODY {
            let origin =
                [0, 1].map(|i| (p[i] - delta[i]).clamp(0., (source[i] - extent[i]).max(0.)));
            return CanvasAction::PanCrop { origin };
        }
        let direction = self.axes(item);
        let anchor = direction.map(|s| if m.alt { 0.5 } else { (1. - s) / 2. });
        let pivot = [0, 1].map(|i| p[i] + extent[i] * anchor[i]);
        let min = world.map(|length| (10. / length).min(1.));
        let max = [0, 1].map(|i| {
            let before = pivot[i];
            let after = source[i] - before;
            let limit = if anchor[i] == 0. {
                after
            } else if anchor[i] == 1. {
                before
            } else {
                2. * before.min(after)
            };
            (limit / extent[i]).max(1.)
        });
        let mut ratio =
            [0, 1].map(|i| 1. + delta[i] * direction[i] * if m.alt { 2. } else { 1. } / extent[i]);
        if m.shift {
            let scale = if direction[0] == 0. {
                ratio[1]
            } else if direction[1] == 0. {
                ratio[0]
            } else {
                ratio[0].max(ratio[1])
            };
            ratio = [scale.clamp(min[0].max(min[1]), max[0].min(max[1])); 2];
        }
        let length = [0, 1].map(|i| (extent[i] * ratio[i].clamp(min[i], max[i])).min(source[i]));
        let [x, y] =
            [0, 1].map(|i| (pivot[i] - length[i] * anchor[i]).clamp(0., source[i] - length[i]));
        CanvasAction::Crop {
            bounds: CanvasRect {
                x,
                y,
                width: length[0],
                height: length[1],
            },
        }
    }
}

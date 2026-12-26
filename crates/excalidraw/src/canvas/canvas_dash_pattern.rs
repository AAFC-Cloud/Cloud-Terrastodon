use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::canvas_path::CURVE_STEPS;
use crate::ExcalidrawStrokeStyle;
use std::f64::consts::FRAC_PI_2;
use std::f64::consts::SQRT_2;
use std::f64::consts::TAU;

/// Dashes in local drawing units for a particular viewport. A path may
/// cross the canvas for millions of units. Clip first and carry the phase
/// through hidden spans, so zooming and panning never restart the pattern.
#[derive(Clone, Copy)]
pub struct CanvasDashPattern {
    length: f64,
    period: f64,
    clip: CanvasRect,
    diagonal: f64,
}

impl CanvasDashPattern {
    /// Once a full dash and gap occupy less than two physical pixels,
    /// sampling them produces aliasing. Use a continuous stroke at that scale.
    pub fn visible(item: &CanvasElement, view: CanvasRect, scale: f64) -> Option<Self> {
        let [length, gap] = item.dash_lengths()?;
        let period = length + gap;
        if !scale.is_finite() || scale * period < 2. {
            return None;
        }
        // Reject impossible viewport/scale pairs before the dash increment
        // loses precision. Native windows and PNGs use u32 pixel dimensions.
        if view.width.max(view.height) * scale > f64::from(u32::MAX) {
            return None;
        }
        let mut clip = view.expand(item.stroke_width() * 0.5 + 1. / scale);
        if clip.validate().is_err() {
            return None;
        }
        let diagonal = clip.width.hypot(clip.height);
        if item.angle != 0. {
            let [x, y] = [clip.x, clip.y];
            let [r, b] = clip.end();
            let corners = [[x, y], [x, b], [r, b], [r, y]];
            clip = CanvasRect::enclosing(&corners.map(|p| item.rotate(p, true)))?;
        }
        Some(Self {
            length,
            period,
            clip,
            diagonal,
        })
    }

    /// Emit one polyline per visible dash. Keeping the inside vertices
    /// together avoids dark overlapping caps on translucent curves and bends.
    pub fn runs(&self, path: &[[f64; 2]], mut visit: impl FnMut(&[[f64; 2]])) {
        let closed = path.first() == path.last();
        let mut first = Vec::new();
        let mut current = Vec::new();
        self.pieces(path, |a, b, continues| {
            if !continues || current.last() != Some(&a) {
                if closed && first.is_empty() && current.first() == path.first() {
                    std::mem::swap(&mut current, &mut first);
                } else if !current.is_empty() {
                    visit(&current);
                    current.clear();
                }
                current.push(a);
            }
            current.push(b);
        });
        // A closed outline may begin and end inside painted spans.
        if !first.is_empty() {
            if current.last() == first.first() {
                current.extend(first.into_iter().skip(1));
            } else {
                visit(&first);
            }
        }
        if !current.is_empty() {
            visit(&current);
        }
    }

    /// Measure from the clipped origin to keep increments representable
    /// far from the world origin. Retain exact vertices at interior joins.
    fn pieces(&self, path: &[[f64; 2]], mut visit: impl FnMut([f64; 2], [f64; 2], bool)) {
        let mut phase = 0.;
        for pair in path.windows(2) {
            let a = pair[0];
            let dx = pair[1][0] - a[0];
            let dy = pair[1][1] - a[1];
            let span = dx.hypot(dy);
            if span == 0. || !span.is_finite() {
                continue;
            }
            let dir = [dx / span, dy / span];
            if let Some((from, to)) = self.visible_interval(a, dir, span) {
                let origin = [0, 1].map(|i| dir[i].mul_add(from, a[i]));
                let at = |s: f64| [0, 1].map(|i| dir[i].mul_add(s, origin[i]));
                let mut offset = -((phase + from % self.period) % self.period);
                // Rotating an enclosing box back to local coordinates can
                // magnify cancellation at extreme positions. A segment in
                // that box spans at most sqrt(2) times the original diagonal.
                let visible = (to - from).min(self.diagonal * SQRT_2);
                while offset < visible {
                    let start = offset.max(0.);
                    let end = (offset + self.length).min(visible);
                    if start < end {
                        let at_vertex = from == 0. && start == 0.;
                        let p = if at_vertex { a } else { at(start) };
                        let q = if to == span && end == to - from {
                            pair[1]
                        } else {
                            at(end)
                        };
                        if p != q {
                            visit(p, q, at_vertex && phase > 0. && phase < self.length);
                        }
                    }
                    offset += self.period;
                }
            }
            phase = (phase + span % self.period) % self.period;
        }
    }

    fn visible_interval(&self, start: [f64; 2], dir: [f64; 2], length: f64) -> Option<(f64, f64)> {
        let min = [self.clip.x, self.clip.y];
        let max = self.clip.end();
        let mut from = 0.0_f64;
        let mut to = length;
        for axis in 0..2 {
            let (x, d) = (start[axis], dir[axis]);
            if d == 0. {
                if x < min[axis] || x > max[axis] {
                    return None;
                }
                continue;
            }
            let enter = (min[axis] - x) / d;
            let leave = (max[axis] - x) / d;
            from = from.max(enter.min(leave));
            to = to.min(enter.max(leave));
        }
        (to > from).then_some((from, to))
    }
}

impl CanvasElement {
    pub fn can_style_stroke(&self) -> bool {
        self.card.is_none() && (self.kind.is_shape() || self.kind.is_path())
    }

    /// [Excalidraw stroke spacing](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/shape.ts#L172).
    pub fn dash_lengths(&self) -> Option<[f64; 2]> {
        if !self.can_style_stroke() {
            return None;
        }
        match self.stroke_style? {
            ExcalidrawStrokeStyle::Solid => None,
            ExcalidrawStrokeStyle::Dashed => Some([8., 8. + self.weight]),
            ExcalidrawStrokeStyle::Dotted => Some([1.5, 6. + self.weight]),
        }
    }

    pub fn stroke_width(&self) -> f64 {
        self.weight
            + if self.dash_lengths().is_some() {
                0.5
            } else {
                0.
            }
    }

    /// Close each shape at the SVG path origin. Use the same sampling as
    /// the native curve painter, independent of the current layout or zoom.
    pub fn stroke_outline(&self) -> Vec<[f64; 2]> {
        let b = self.bounds;
        let [x, y] = [b.x, b.y];
        let [r, bottom] = b.end();
        let [cx, cy] = b.center();
        let mut points = Vec::new();
        let steps = CURVE_STEPS;
        match self.kind {
            CanvasElementKind::Ellipse => {
                for i in 0..4 * steps {
                    let (sin, cos) = (TAU * f64::from(i) / f64::from(4 * steps)).sin_cos();
                    points.push([cx + cos * b.width / 2., cy + sin * b.height / 2.]);
                }
            }
            CanvasElementKind::Diamond => {
                points.extend([[x, cy], [cx, y], [r, cy], [cx, bottom]]);
            }
            CanvasElementKind::Rectangle if self.rounded => {
                let radius = (b.height.min(b.width) * 0.25).min(18.);
                points.push([x + radius, y]);
                for (theta, a, z) in [
                    (-1., r - radius, y + radius),
                    (0., r - radius, bottom - radius),
                    (1., x + radius, bottom - radius),
                    (2., x + radius, y + radius),
                ] {
                    for i in 0..=steps {
                        let angle = (theta + f64::from(i) / f64::from(steps)) * FRAC_PI_2;
                        let (sin, cos) = angle.sin_cos();
                        points.push([a + radius * cos, z + radius * sin]);
                    }
                }
                if let Some(end) = points.last_mut() {
                    *end = [x + radius, y];
                }
                return points;
            }
            CanvasElementKind::Rectangle => {
                points.extend([[x, y], [r, y], [r, bottom], [x, bottom]]);
            }
            _ => return points,
        }
        if let Some(&first) = points.first() {
            points.push(first);
        }
        points
    }
}

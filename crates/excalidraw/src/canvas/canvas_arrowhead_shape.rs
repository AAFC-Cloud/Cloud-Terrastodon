use super::CanvasRect;
use super::canvas_element::distance_to_segment;
use crate::ExcalidrawArrowhead;
use std::f64::consts::TAU;

/// World-space terminal shapes shared by the editor, picker and static
/// exports. A hollow terminal masks the line beneath it with the paper color.
#[derive(Debug)]
pub enum CanvasArrowheadShape {
    Stroke(Vec<[f64; 2]>),
    Solid(Vec<[f64; 2]>),
    Hollow(Vec<[f64; 2]>),
}

impl CanvasArrowheadShape {
    pub fn points(&self) -> &[[f64; 2]] {
        match self {
            Self::Stroke(p) | Self::Solid(p) | Self::Hollow(p) => p,
        }
    }

    /// Pick the outline and the body of closed markers, including the
    /// paper-colored center of an outline symbol.
    pub(super) fn hit(&self, [x, y]: [f64; 2], tolerance: f64) -> bool {
        let points = self.points();
        let closed = !matches!(self, Self::Stroke(_));
        let count = if closed {
            points.len()
        } else {
            points.len().saturating_sub(1)
        };
        let mut inside = false;
        for i in 0..count {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            if distance_to_segment([x, y], a, b) <= tolerance {
                return true;
            }
            if closed
                && (a[1] > y) != (b[1] > y)
                && x < a[0] + (b[0] - a[0]) * ((y - a[1]) / (b[1] - a[1]))
            {
                inside = !inside;
            }
        }
        inside
    }

    /// Draw only the exposed shaft when a translucent marker cannot mask
    /// the line below it. A zero-or-many circle is inset, so both pieces
    /// on either side of that circle must survive.
    pub fn paint_shaft(path: &[[f64; 2]], heads: &[Self], mut line: impl FnMut(&[[f64; 2]])) {
        let mut pieces: Option<Vec<Vec<[f64; 2]>>> = None;
        for head in heads {
            let Self::Hollow(points) = head else { continue };
            let Some(bounds) = CanvasRect::enclosing(points) else {
                continue;
            };
            let mut exposed = Vec::new();
            if let Some(paths) = pieces {
                for path in paths {
                    split_stroke(&path, points, bounds, &mut exposed);
                }
            } else {
                split_stroke(path, points, bounds, &mut exposed);
            }
            pieces = Some(exposed);
        }
        if let Some(paths) = pieces {
            for path in paths {
                line(&path);
            }
        } else {
            line(path);
        }
    }

    /// Use the same terminal size for a saved path and its live preview.
    /// The logical segment determines the space available, while the
    /// tessellated stroke determines its direction at a curved tip.
    pub fn along(
        points: &[[f64; 2]],
        path: &[[f64; 2]],
        weight: f64,
        curved: bool,
        ends: [Option<ExcalidrawArrowhead>; 2],
    ) -> Vec<Self> {
        let mut shapes = Vec::new();
        for (i, head) in ends.into_iter().enumerate() {
            let Some(head) = head else { continue };
            let mut vertices = points.iter().copied();
            let mut next = || {
                if i == 0 {
                    vertices.next()
                } else {
                    vertices.next_back()
                }
            };
            let (Some(tip), Some(corner)) = (next(), next()) else {
                continue;
            };
            let neighbor = if i == 0 {
                path.iter().find(|&&p| p != tip)
            } else {
                path.iter().rev().find(|&&p| p != tip)
            };
            let Some(&[x, y]) = neighbor else { continue };
            let (dx, dy) = (x - tip[0], y - tip[1]);
            let distance = dx.hypot(dy);
            if distance <= f64::EPSILON || !distance.is_finite() {
                continue;
            }
            let inside = [dx / distance, dy / distance];
            let vertex = |along: f64, across: f64| {
                [
                    tip[0] + inside[0] * along - inside[1] * across,
                    tip[1] + inside[1] * along + inside[0] * across,
                ]
            };
            let leg = [corner[0] - tip[0], corner[1] - tip[1]];
            let length = leg[0].hypot(leg[1]);
            if length <= f64::EPSILON || !length.is_finite() {
                continue;
            }
            let turn = next().and_then(|p| {
                let (x, y) = (p[0] - corner[0], p[1] - corner[1]);
                let previous = x.hypot(y);
                if previous == 0. {
                    return None;
                }
                let cosine =
                    (leg[0] / length) * (x / previous) + (leg[1] / length) * (y / previous);
                Some((previous, cosine.clamp(-1., 1.).acos()))
            });
            let size = |part| terminal_size(part, length, weight, turn, curved);
            let circle = |offset: f64, diameter: f64| {
                let radius = diameter.max(0.) / 2.;
                (0..40)
                    .map(|j| {
                        let angle = f64::from(j) * TAU / 40.;
                        vertex(offset + radius * angle.cos(), radius * angle.sin())
                    })
                    .collect::<Vec<_>>()
            };
            use ExcalidrawArrowhead::*;
            match head {
                Circle | CircleOutline => {
                    let p = circle(0., size(head) + weight - 2.);
                    shapes.push(if head == Circle {
                        Self::Solid(p)
                    } else {
                        Self::Hollow(p)
                    });
                }
                Bar => {
                    let width = size(head);
                    shapes.push(Self::Stroke(vec![vertex(0., -width), vertex(0., width)]));
                }
                Arrow | Triangle | TriangleOutline | Diamond | DiamondOutline => {
                    let span = size(head);
                    let angle: f64 = if head == Arrow {
                        arrow_angle(span)
                    } else {
                        25.
                    };
                    let (s, c) = angle.to_radians().sin_cos();
                    let (left, right) = (vertex(c * span, s * span), vertex(c * span, -s * span));
                    if head == Arrow {
                        shapes.push(Self::Stroke(vec![left, tip, right]));
                        continue;
                    }
                    let mut p = vec![left, tip, right];
                    if matches!(head, Diamond | DiamondOutline) {
                        p.push(vertex(2. * span, 0.));
                    }
                    shapes.push(if matches!(head, Diamond | Triangle) {
                        Self::Solid(p)
                    } else {
                        Self::Hollow(p)
                    });
                }
                CardinalityOne
                | CardinalityMany
                | CardinalityOneOrMany
                | CardinalityExactlyOne
                | CardinalityZeroOrOne
                | CardinalityZeroOrMany => {
                    // Keep composite markers legible as a unit on short legs.
                    let many = matches!(
                        head,
                        CardinalityMany | CardinalityOneOrMany | CardinalityZeroOrMany
                    );
                    let zero = matches!(head, CardinalityZeroOrOne | CardinalityZeroOrMany);
                    let scale = (length / if zero { 32. } else { 20. }).min(1.);
                    let (s, c) = 25_f64.to_radians().sin_cos();
                    let bar = |offset: f64| {
                        let x = (c + offset) * 20. * scale;
                        let y = s * 20. * scale;
                        Self::Stroke(vec![vertex(x, -y), vertex(x, y)])
                    };
                    if many {
                        let span = 15. * scale;
                        let (x, y) = (span * (1. - c), span * s);
                        shapes.push(Self::Stroke(vec![
                            vertex(x, -y),
                            vertex(span, 0.),
                            vertex(x, y),
                        ]));
                    }
                    if matches!(head, CardinalityOne | CardinalityExactlyOne) {
                        shapes.push(bar(0.));
                    }
                    if matches!(head, CardinalityExactlyOne | CardinalityZeroOrOne) {
                        shapes.push(bar(-0.5));
                    }
                    if head == CardinalityOneOrMany {
                        shapes.push(bar(-0.25));
                    }
                    if zero {
                        shapes.push(Self::Hollow(circle(
                            22.5 * scale,
                            (15. * scale + weight - 2.) * 0.8,
                        )));
                    }
                }
            }
        }
        shapes
    }
}

fn split_stroke(
    path: &[[f64; 2]],
    polygon: &[[f64; 2]],
    bounds: CanvasRect,
    output: &mut Vec<Vec<[f64; 2]>>,
) {
    let mut visible = Vec::new();
    for &[a, b] in path.array_windows() {
        if !bounds.intersects(CanvasRect::between(a, b)) {
            visible.push(a);
            continue;
        }
        let Some((enter, exit)) = inside_marker(a, b, polygon) else {
            visible.push(a);
            continue;
        };
        let point = |t: f64| std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
        if !visible.is_empty() || enter > 0. {
            visible.push(a);
        }
        if enter > 0. {
            visible.push(point(enter));
        }
        if visible.len() > 1 {
            output.push(std::mem::take(&mut visible));
        }
        if exit < 1. {
            visible.push(point(exit));
        }
    }
    if let Some(&end) = path.last()
        && !visible.is_empty()
    {
        visible.push(end);
        output.push(visible);
    }
}

#[test]
fn a_straight_edge_split_across_vertices_still_hides_the_shaft() {
    let mut outline = vec![[2., -2.], [3., -2.], [4., -2.], [4., 2.], [2., 2.]];
    for _ in 0..2 {
        let head = CanvasArrowheadShape::Hollow(outline.clone());
        let mut segments = Vec::new();
        CanvasArrowheadShape::paint_shaft(&[[0., 0.], [8., 0.]], &[head], |path| {
            segments.push(path.to_owned());
        });
        assert_eq!(
            segments,
            [vec![[0., 0.], [2., 0.]], vec![[4., 0.], [8., 0.]]]
        );
        outline.reverse();
    }
}

#[test]
fn a_rotated_split_edge_never_changes_which_side_is_inside() {
    // Collinearity on this edge is exact only before rotation.
    for degrees in 1..90 {
        let (s, c) = f64::from(degrees).to_radians().sin_cos();
        let rotate = |[x, y]: [f64; 2]| [x * c - y * s, x * s + y * c];
        for direction in [-1., 1.] {
            let mut outline = [[2., -2.], [3., -2.], [4., -2.], [4., 2.], [2., 2.]];
            for point in &mut outline {
                point[1] *= direction;
            }
            let outline = outline.map(rotate);
            let interval = inside_marker(rotate([0., 0.]), rotate([8., 0.]), &outline);
            let Some((start, end)) = interval else {
                panic!("Lost the interior at {degrees} degrees, winding {direction}");
            };
            assert!((start - 0.25).abs() < 1e-12 && (end - 0.5).abs() < 1e-12);
        }
    }
}

/// Clip one segment against the inward half-planes of a convex marker.
/// Both winding directions are valid. A point of tangency hides no length.
fn inside_marker(a: [f64; 2], b: [f64; 2], polygon: &[[f64; 2]]) -> Option<(f64, f64)> {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let (first, rest) = polygon.split_first()?;
    // Sum signed areas relative to the first point. A split straight
    // edge can acquire a tiny turn in either direction after rotation.
    let area: f64 = rest
        .array_windows::<2>()
        .map(|&[p, q]| side(*first, p, q))
        .sum();
    if !area.is_finite() || area == 0. {
        return None;
    }
    let orientation = area.signum();
    let (mut enter, mut exit) = (0_f64, 1_f64);
    for (&p, &q) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
        let start = side(p, q, a) * orientation;
        let end = side(p, q, b) * orientation;
        if start < 0. && end < 0. {
            return None;
        }
        if start < 0. {
            enter = enter.max(start / (start - end));
        } else if end < 0. {
            exit = exit.min(start / (start - end));
        }
        if enter >= exit {
            return None;
        }
    }
    Some((enter, exit))
}

fn arrow_angle(span: f64) -> f64 {
    20. + 10. * ((25. - span) / 15.).clamp(0., 1.)
}

/// Excalidraw 82d5847e5, packages/element/src/bounds.ts. A terminal normally
/// has half the final leg. On a straight path it may borrow some room from
/// the preceding leg when the two strokes still clear each other.
fn terminal_size(
    head: ExcalidrawArrowhead,
    length: f64,
    weight: f64,
    corner: Option<(f64, f64)>,
    curved: bool,
) -> f64 {
    use ExcalidrawArrowhead::*;
    let (cap, fraction): (f64, f64) = match head {
        Arrow => (25., 0.5),
        Diamond | DiamondOutline => (12., 0.25),
        _ => (15., 0.5),
    };
    let base = cap.min(length * fraction);
    let Some((previous, turn)) = corner else {
        return base;
    };
    if base == cap {
        return cap;
    }
    let half = (previous + length) * 0.5;
    let clearance = |degrees: f64, gap: f64| {
        let angle = degrees.to_radians();
        if turn <= angle {
            half
        } else {
            (length * turn.sin() - gap) / (turn - angle).sin()
        }
    };
    let extended = match head {
        Circle | CircleOutline => half,
        _ if curved => base,
        Bar => length / (turn * 0.5).tan(),
        Diamond | DiamondOutline => length * 0.5,
        Triangle | TriangleOutline => clearance(25., 0.),
        Arrow => (cap * 0.5)
            .min(clearance(arrow_angle(cap * 0.5), weight))
            .min(clearance(arrow_angle(0.), weight)),
        _ => base,
    };
    base.max(extended.min(half).min(cap))
}

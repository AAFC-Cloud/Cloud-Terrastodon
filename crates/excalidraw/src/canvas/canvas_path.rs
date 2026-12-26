use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::array::from_fn;
use std::borrow::Cow;

// Keep long, tight bends smooth on high-density displays. Sampling
// remains independent of the viewport so hit tests and export agree.
pub(super) const CURVE_STEPS: u32 = 32;

impl CanvasElement {
    /// The painter, hit test, labels and static exports use this same path.
    pub fn path(&self) -> Cow<'_, [[f64; 2]]> {
        if self.elbowed && self.points.len() >= 3 {
            return Cow::Owned(elbow_path(&self.points));
        }
        self.routed_curve()
            .unwrap_or_else(|| interpolated_path(&self.points, self.rounded))
    }

    /// A Catmull-Rom curve can bow outside the box enclosing its vertices.
    /// Bound each span by the control polygons of its two cubic Bezier
    /// halves. This takes no allocation and avoids tessellating offscreen
    /// paths just to decide whether to draw them.
    pub(super) fn spline_bounds(&self) -> CanvasRect {
        let mut bounds = self.bounds;
        if self.elbowed || !self.rounded || self.points.len() < 3 {
            return bounds;
        }
        let midpoint = |p: [f64; 2], q: [f64; 2]| [p[0].midpoint(q[0]), p[1].midpoint(q[1])];
        for i in 0..self.points.len() - 1 {
            let [a, b, c, d] = span(&self.points, i);
            let left = from_fn(|j| b[j] + (c[j] - a[j]) / 6.);
            let right = from_fn(|j| c[j] - (d[j] - b[j]) / 6.);
            if bounds.contains(left) && bounds.contains(right) {
                continue;
            }
            // Split once at t = 0.5 to avoid large margins at sharp turns.
            let p = midpoint(b, left);
            let q = midpoint(left, right);
            let r = midpoint(right, c);
            for point in [p, midpoint(p, q), midpoint(q, r), r] {
                bounds = bounds.union(CanvasRect::between(point, point));
            }
        }
        bounds
    }

    /// Elbows and JSON Canvas edges have their own routing constraints.
    /// Freehand samples can carry pressure values indexed by point.
    pub fn can_edit_bends(&self) -> bool {
        matches!(
            self.kind,
            CanvasElementKind::Line | CanvasElementKind::Arrow
        ) && !self.locked
            && self.angle == 0.
            && !self.fixed_route
            && !self.json_edge
            && self.points.len() >= 2
    }

    /// Each handle carries the index that inserting a point there would give
    /// it. Use half the length of the drawn segment even for curved paths.
    pub fn bend_handles(&self, minimum_length: f64) -> impl Iterator<Item = (usize, [f64; 2])> {
        let points = if self.can_edit_bends() {
            self.points.as_slice()
        } else {
            &[]
        };
        let path = interpolated_path(points, self.rounded);
        let stride = if path.len() == points.len() {
            1
        } else {
            CURVE_STEPS as usize
        };
        (1..points.len()).filter_map(move |index| {
            let end = index * stride;
            let (at, length) = path_position(&path[end - stride..=end], 0.5)?;
            (length >= minimum_length && length > 0.).then_some((index, at))
        })
    }

    /// Project a new interior vertex for both the drag preview and commit.
    pub fn with_bend(&self, index: usize, at: [f64; 2]) -> Result<Self> {
        ensure!(
            self.can_edit_bends(),
            "Select an editable line or arrow with free bends"
        );
        ensure!(
            index > 0 && index < self.points.len(),
            "Insert a point between two existing vertices"
        );
        ensure!(
            at.iter().all(|x| x.is_finite()),
            "Use a finite bend position"
        );
        ensure!(
            self.points[index - 1] != at && self.points[index] != at,
            "A bend must be distinct from its neighbors"
        );
        let mut result = self.clone();
        result.points.insert(index, at);
        result.bounds =
            CanvasRect::enclosing(&result.points).ok_or_else(|| eyre!("Path has no points"))?;
        result.bounds.validate()?;
        Ok(result)
    }

    /// Endpoints and constrained paths have no removable bend here.
    pub fn is_bend(&self, index: usize) -> bool {
        self.can_edit_bends() && index > 0 && index < self.points.len() - 1
    }

    pub(super) fn without_bend(&self, index: usize) -> Result<Vec<[f64; 2]>> {
        ensure!(
            self.is_bend(index),
            "Choose an interior point of an editable line or arrow"
        );
        ensure!(
            self.points[index - 1] != self.points[index + 1],
            "Removing this bend would join coincident points"
        );
        let mut points = self.points.clone();
        points.remove(index);
        Ok(points)
    }
}

/// Locate a fraction of a polyline's total length and return both. Labels
/// and bend handles use the same interpolation as the visible stroke.
pub(super) fn path_position(path: &[[f64; 2]], fraction: f64) -> Option<([f64; 2], f64)> {
    let distance = |p: &[[f64; 2]]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
    let total: f64 = path.windows(2).map(distance).sum();
    let mut left = total * fraction.clamp(0., 1.);
    for pair in path.windows(2) {
        let length = distance(pair);
        if length > 0. && length >= left {
            let at = from_fn(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * (left / length));
            return Some((at, total));
        }
        left -= length;
    }
    Some((*path.last()?, total))
}

// Upstream packages/element/tests/shape.test.ts, including a jog created by
// lining up a fixed segment. Only the visible stroke is simplified.
#[test]
fn elbow_jogs_rounding_and_short_turns() {
    let route = elbow_path(&[
        [0., 0.],
        [44., 0.],
        [44., -1e-12],
        [195., -1e-12],
        [195., 34.],
    ]);
    assert!(route.iter().all(|p| (p[0] - 44.).abs() > 1.));
    assert!(
        route
            .iter()
            .any(|p| (p[0] - 191.).abs() < 1e-9 && (p[1] - 4.).abs() < 1e-9)
    );
    // Suppressing a visible half-unit drift tilts the merged leg. The
    // downstream corner still needs its sixteen-unit tangent on each axis.
    let drift = [[0., 0.], [44., 0.], [44., 0.5], [195., 0.5], [195., 34.]];
    for reversed in [false, true] {
        let mut points = drift;
        if reversed {
            points.reverse();
        }
        let path = elbow_path(&points);
        assert_eq!(path.first(), points.first());
        assert_eq!(path.last(), points.last());
        for p in [[179., 0.5], [191., 4.5], [195., 16.5]] {
            assert!(path.contains(&p), "missing tangent or midpoint {p:?}");
        }
    }
    for end in [[100.5, 0.5], [0., 0.5]] {
        let path = elbow_path(&[[0., 0.], [100., 0.], [100., 0.5], end, [end[0], 50.]]);
        assert!(path.contains(&[99.75, 0.]));
        assert!(path.contains(&[100., 0.25]));
        assert!(
            path.iter()
                .any(|p| p[0] == end[0] && p[1] > 0.5 && p[1] < 50.)
        );
        assert!(path.windows(2).all(|p| p[0] != p[1]));
    }
}

#[test]
fn short_elbows_share_the_tilted_midpoint_and_never_reverse() {
    let route = [
        [0., -60.],
        [0., 0.],
        [10., 0.],
        [10., 0.5],
        [20., 0.5],
        [20., 60.5],
    ];
    for transpose in [false, true] {
        let mut points = route;
        let mut middle = [10., 0.25];
        if transpose {
            for point in &mut points {
                point.swap(0, 1);
            }
            middle.swap(0, 1);
        }
        for backwards in [false, true] {
            if backwards {
                points.reverse();
            }
            let mut path = elbow_path(&points);
            if backwards {
                path.reverse();
            }
            assert!(
                path.windows(2)
                    .all(|p| p[0][0] <= p[1][0] && p[0][1] <= p[1][1]),
                "Adjacent corners reversed on a short tilted leg"
            );
            assert!(path.contains(&middle));
        }
    }
}

#[test]
fn an_imported_diagonal_elbow_keeps_its_original_vertex() {
    let points = [[0., 0.], [100., 99.], [199., 199.]];
    assert_eq!(elbow_path(&points), points);
}

/// Excalidraw hides a subpixel jog between longer segments travelling in
/// the same direction. Keep short U-turns and runs of short segments.
fn elbow_vertices(points: &[[f64; 2]]) -> Cow<'_, [[f64; 2]]> {
    let mut kept = Vec::new();
    let mut from = 0;
    for (i, &[a, b, c, d]) in points.array_windows::<4>().enumerate() {
        if (b[0] - c[0]).hypot(b[1] - c[1]) >= 1. {
            continue;
        }
        let [x, y] = [b[0] - a[0], b[1] - a[1]];
        let [u, v] = [d[0] - c[0], d[1] - c[1]];
        if x.hypot(y) >= 1. && u.hypot(v) >= 1. && x * u + y * v > 0. {
            kept.extend_from_slice(&points[from..i + 1]);
            from = i + 3;
        }
    }
    if from == 0 {
        return Cow::Borrowed(points);
    }
    kept.extend_from_slice(&points[from..]);
    Cow::Owned(kept)
}

/// Excalidraw shape.ts trims each elbow by up to 16 world units. Never
/// consume more than half of either leg or change the stored route.
fn elbow_path(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    const STEPS: u32 = 12;
    let points = elbow_vertices(points);
    let mut path = vec![points[0]];
    for triple in points.windows(3) {
        let [x, y] = triple[1];
        let offset = |[u, v]: [f64; 2]| [u - x, v - y];
        let a = offset(triple[0]);
        let b = offset(triple[2]);
        // A hidden jog can leave a subpixel sideways offset. Larger
        // diagonals in an imported route have no axis-aligned heading.
        let span = |[x, y]: [f64; 2]| x.abs().max(y.abs());
        let diagonal = |[x, y]: [f64; 2]| {
            x != 0. && y != 0. && (x.abs().min(y.abs()) >= 1. || x.abs().max(y.abs()) < 1.)
        };
        let horizontal = |[x, y]: [f64; 2]| x.abs() > y.abs();
        if diagonal(a) || diagonal(b) || horizontal(a) == horizontal(b) {
            path.push([x, y]);
            continue;
        }
        const RADIUS: f64 = 16.;
        let radius = RADIUS.min(0.5 * span(a)).min(0.5 * span(b));
        if radius == 0. {
            path.push([x, y]);
            continue;
        }
        let tangent = |p: [f64; 2]| {
            // Two bends can exhaust a short leg. Cut back along the
            // actual segment so they meet at one midpoint. Longer runs
            // keep the axis-aligned tangents from upstream shape.ts.
            if span(p) <= 2. * RADIUS {
                p.map(|v| v / span(p))
            } else if horizontal(p) {
                [p[0].signum(), 0.]
            } else {
                [0., p[1].signum()]
            }
        };
        let a = tangent(a);
        let b = tangent(b);
        for step in 0..=STEPS {
            let t = f64::from(step) / f64::from(STEPS);
            let left = (1. - t).powi(2) * radius;
            let right = t * t * radius;
            path.push([
                x + a[0] * left + b[0] * right,
                y + a[1] * left + b[1] * right,
            ]);
        }
    }
    path.push(points[points.len() - 1]);
    path.dedup();
    path
}

fn span(points: &[[f64; 2]], i: usize) -> [[f64; 2]; 4] {
    [
        points[i.saturating_sub(1)],
        points[i],
        points[i + 1],
        points[(i + 2).min(points.len() - 1)],
    ]
}

pub fn interpolated_path(points: &[[f64; 2]], rounded: bool) -> Cow<'_, [[f64; 2]]> {
    if !rounded || points.len() < 3 {
        return Cow::Borrowed(points);
    }
    let mut path = Vec::with_capacity((points.len() - 1) * CURVE_STEPS as usize + 1);
    path.push(points[0]);
    for i in 0..points.len() - 1 {
        let [a, b, c, d] = span(points, i);
        for step in 1..=CURVE_STEPS {
            let t = f64::from(step) / f64::from(CURVE_STEPS);
            let coord = |j: usize| {
                b[j] + t
                    * 0.5
                    * ((c[j] - a[j])
                        + t * ((2. * a[j] - 5. * b[j] + 4. * c[j] - d[j])
                            + t * (3. * (b[j] - c[j]) + d[j] - a[j])))
            };
            path.push([coord(0), coord(1)]);
        }
    }
    Cow::Owned(path)
}

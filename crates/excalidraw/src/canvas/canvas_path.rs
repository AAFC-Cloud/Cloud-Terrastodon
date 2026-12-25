use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::borrow::Cow;

// Keep long, tight bends smooth on high-density displays. Sampling
// remains independent of the viewport so hit tests and export agree.
const CURVE_STEPS: u32 = 32;

impl CanvasElement {
    /// A continuous interpolating spline for rounded multi-point lines.
    /// The painter, hit test and static export share the same geometry.
    pub fn path(&self) -> Cow<'_, [[f64; 2]]> {
        self.routed_curve()
            .unwrap_or_else(|| interpolated_path(&self.points, self.rounded))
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
            let at =
                std::array::from_fn(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * (left / length));
            return Some((at, total));
        }
        left -= length;
    }
    Some((*path.last()?, total))
}

pub fn interpolated_path(points: &[[f64; 2]], rounded: bool) -> Cow<'_, [[f64; 2]]> {
    if !rounded || points.len() < 3 {
        return Cow::Borrowed(points);
    }
    let mut path = Vec::with_capacity((points.len() - 1) * CURVE_STEPS as usize + 1);
    path.push(points[0]);
    for i in 0..points.len() - 1 {
        let a = points[i.saturating_sub(1)];
        let b = points[i];
        let c = points[i + 1];
        let d = points[(i + 2).min(points.len() - 1)];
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

use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasRect;
use super::JsonCanvasSide;
use eyre::Result;
use std::borrow::Cow;
use std::collections::HashMap;

impl CanvasDrawing {
    /// JSON Canvas specifies node sides but no control points. Derive the
    /// tangents from the resolved ports, including implicit sides. Keep the
    /// stored path and any individually edited bends exactly as supplied.
    pub(super) fn resolve_json_routes(&mut self) -> Result<()> {
        if !self.elements.iter().any(|e| e.json_edge) {
            return Ok(());
        }
        let nodes: HashMap<_, _> = self
            .elements
            .iter()
            .filter(|e| !e.kind.is_path())
            .map(|e| (e.id.clone(), e.bounds))
            .collect();
        for edge in self.elements.iter_mut().filter(|e| e.json_edge) {
            if let [a, b] = edge.points.as_slice()
                && let [Some(start), Some(end)] = &edge.bindings
                && let Some(from) = nodes.get(&start.element_id)
                && let Some(to) = nodes.get(&end.element_id)
            {
                edge.json_sides = Some([
                    JsonCanvasSide::facing(*from, *a),
                    JsonCanvasSide::facing(*to, *b),
                ]);
            }
            edge.layout_edge_caption()?;
        }
        Ok(())
    }
}

impl JsonCanvasSide {
    fn tangent(self) -> [f64; 2] {
        match self {
            Self::Top => [0., -1.],
            Self::Bottom => [0., 1.],
            Self::Left => [-1., 0.],
            Self::Right => [1., 0.],
        }
    }
}

impl CanvasElement {
    fn controls(&self) -> Option<[[f64; 2]; 4]> {
        let [a, b] = self.points.as_slice() else {
            return None;
        };
        let [u, v] = self.json_sides?.map(JsonCanvasSide::tangent);
        let [x, y] = [b[0] - a[0], b[1] - a[1]];
        let span = x.hypot(y);
        let length = |normal: [f64; 2], sign: f64| {
            let along = sign * (normal[0] * x + normal[1] * y);
            if along > 0. {
                (along * 0.5).max(span * 0.18)
            } else {
                span * 0.4 + 28.
            }
        };
        let ca = std::array::from_fn(|i| a[i] + u[i] * length(u, 1.));
        let cb = std::array::from_fn(|i| b[i] + v[i] * length(v, -1.));
        Some([*a, ca, cb, *b])
    }

    pub(super) fn route_bounds(&self) -> CanvasRect {
        self.controls()
            .and_then(|points| CanvasRect::enclosing(&points))
            .unwrap_or_else(|| self.spline_bounds())
    }

    pub(super) fn routed_curve(&self) -> Option<Cow<'_, [[f64; 2]]>> {
        let [a, ca, cb, b] = self.controls()?;
        if (a[0] == b[0] && a[0] == ca[0] && a[0] == cb[0])
            || (a[1] == b[1] && a[1] == ca[1] && a[1] == cb[1])
        {
            return Some(Cow::Borrowed(&self.points));
        }
        // Sample both halves of the cubic connector, including its center.
        const STEPS: u32 = 24;
        let path = (0..=STEPS)
            .map(|step| {
                let t = f64::from(step) / f64::from(STEPS);
                let s = 1. - t;
                std::array::from_fn(|i| {
                    s * s * s * a[i]
                        + 3. * s * s * t * ca[i]
                        + 3. * s * t * t * cb[i]
                        + t * t * t * b[i]
                })
            })
            .collect();
        Some(Cow::Owned(path))
    }
}

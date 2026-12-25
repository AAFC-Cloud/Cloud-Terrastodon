use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::number;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

/// Normalize supported CSS colors at the drawing boundary. Never pass an
/// untrusted color attribute through to an SVG or a stylesheet verbatim.
pub fn canvas_rgba(color: &str) -> Option<[u8; 4]> {
    match color.trim() {
        "transparent" | "none" => Some([0; 4]),
        "white" => Some([255; 4]),
        "black" => Some([0, 0, 0, 255]),
        "red" => Some([255, 0, 0, 255]),
        "green" => Some([0, 128, 0, 255]),
        "blue" => Some([0, 0, 255, 255]),
        color => {
            let hex = color.strip_prefix('#')?;
            if !hex.is_ascii() || !matches!(hex.len(), 3 | 4 | 6 | 8) {
                return None;
            }
            let mut rgba = [255; 4];
            let width = if hex.len() <= 4 { 1 } else { 2 };
            for (i, pair) in hex.as_bytes().chunks_exact(width).enumerate() {
                let n = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
                rgba[i] = if width == 1 { n * 17 } else { n };
            }
            Some(rgba)
        }
    }
}

impl CanvasElement {
    /// Normalized texture coordinates. Reversed axes mirror imported images.
    pub(super) fn read_uv(fields: &SceneFields, kind: CanvasElementKind) -> Result<[[f64; 2]; 2]> {
        let mut uv = [[0., 0.], [1., 1.]];
        if kind != CanvasElementKind::Image {
            return Ok(uv);
        }
        if let Some(raw) = fields.get("crop").filter(|r| r.as_str() != "null") {
            let data: SceneFields = facet_json::from_str(raw.as_str())?;
            let field = |key| number(&data, key).ok_or_else(|| eyre!("Missing image crop {key}"));
            let (w, h) = (field("naturalWidth")?, field("naturalHeight")?);
            ensure!(w > 0. && h > 0., "Invalid image crop dimensions");
            let x = field("x")? / w;
            let y = field("y")? / h;
            uv = [
                [x.max(0.), y.max(0.)],
                [
                    (x + field("width")? / w).min(1.),
                    (y + field("height")? / h).min(1.),
                ],
            ];
            ensure!(
                uv[0][0] < uv[1][0] && uv[0][1] < uv[1][1],
                "Image crop is outside its source"
            );
        }
        if let Some(raw) = fields.get("scale").filter(|r| r.as_str() != "null") {
            let scale: [f64; 2] = facet_json::from_str(raw.as_str())?;
            for (axis, n) in scale.iter().enumerate() {
                if *n < 0. {
                    let [a, b] = &mut uv;
                    std::mem::swap(&mut a[axis], &mut b[axis]);
                }
            }
        }
        Ok(uv)
    }

    /// Where the full uncropped image lies in world space. Callers clip it
    /// to the element bounds before rotation.
    pub fn image_source_bounds(&self) -> CanvasRect {
        let b = self.bounds;
        let [[u, v], [r, t]] = self.uv;
        let width = b.width / (r - u).abs();
        let height = b.height / (t - v).abs();
        CanvasRect {
            x: b.x - u.min(r) * width,
            y: b.y - v.min(t) * height,
            width,
            height,
        }
    }

    pub fn arrowheads(&self) -> Vec<[[f64; 2]; 3]> {
        if !(self.start_arrow || self.end_arrow) {
            return Vec::new();
        }
        canvas_arrowheads(
            &self.path(),
            self.weight,
            self.bounds,
            self.start_arrow,
            self.end_arrow,
        )
    }
}

/// Use the same arrowheads while drawing, when displaying a saved path and
/// during static export. The input is the interpolated path in world space.
pub fn canvas_arrowheads(
    points: &[[f64; 2]],
    weight: f64,
    bounds: CanvasRect,
    start_arrow: bool,
    end_arrow: bool,
) -> Vec<[[f64; 2]; 3]> {
    let mut heads = Vec::new();
    let mut wing = |p: [f64; 2], q: [f64; 2]| {
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let len = dx.hypot(dy);
        if len < f64::EPSILON {
            return;
        }
        let s = (10. + weight * 2.).min(bounds.width.hypot(bounds.height) * 0.35) / len;
        let (x, y) = (dx * s, dy * s);
        heads.push([
            [p[0] + x - y * 0.45, p[1] + y + x * 0.45],
            p,
            [p[0] + x + y * 0.45, p[1] + y - x * 0.45],
        ]);
    };
    if let Some(&start) = points.first()
        && start_arrow
        && let Some(&next) = points.iter().find(|&&p| p != start)
    {
        wing(start, next);
    }
    if let Some(&end) = points.last()
        && end_arrow
        && let Some(&prev) = points.iter().rev().find(|&&p| p != end)
    {
        wing(end, prev);
    }
    heads
}

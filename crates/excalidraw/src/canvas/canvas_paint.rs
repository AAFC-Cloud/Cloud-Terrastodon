use super::CanvasArrowheadShape;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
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
        if let Some(raw) = non_null(fields, "crop") {
            let data: SceneFields = facet_json::from_str(raw)?;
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
        if let Some(raw) = non_null(fields, "scale") {
            let scale: [f64; 2] = facet_json::from_str(raw)?;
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

    pub fn arrowheads(&self, path: &[[f64; 2]]) -> Vec<CanvasArrowheadShape> {
        CanvasArrowheadShape::along(
            &self.points,
            path,
            self.weight,
            self.rounded && !self.elbowed,
            [self.start_arrowhead, self.end_arrowhead],
        )
    }
}

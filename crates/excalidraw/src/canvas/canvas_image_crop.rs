use super::CanvasAction;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::canvas_document::validate_box;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

/// A validated, non-destructive edit to the source rectangle. The visible
/// world frame, source pixels and oriented texture must change together.
/// Use the original raster dimensions, even when viewing a tiny preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasImageCrop {
    source: [u32; 2],
    pixels: CanvasRect,
    bounds: CanvasRect,
    uv: [[f64; 2]; 2],
}

impl CanvasImageCrop {
    /// Absolute pixels before reflection. Preserve fractional crops on
    /// resized images, including when the display and source ratios differ.
    pub fn pixels(item: &CanvasElement, source: [u32; 2]) -> CanvasRect {
        let [w, h] = source.map(f64::from);
        let [[u, v], [r, t]] = item.uv;
        CanvasRect::between([u * w, v * h], [r * w, t * h])
    }

    pub fn resolve(item: &CanvasElement, source: [u32; 2], action: &CanvasAction) -> Result<Self> {
        ensure!(
            item.kind == CanvasElementKind::Image && !item.locked,
            "Select one unlocked image to crop"
        );
        validate_box(item.bounds)?;
        ensure!(!source.contains(&0), "Invalid source image dimensions");
        let [w, h] = source.map(f64::from);
        let full = CanvasRect::between([0., 0.], [w, h]);
        let old = Self::pixels(item, source);
        validate_box(old)?;
        let mut pixels = match action {
            CanvasAction::Crop { bounds } => *bounds,
            CanvasAction::PanCrop { origin: [x, y] } => CanvasRect {
                x: *x,
                y: *y,
                ..old
            },
            CanvasAction::ResetCrop => full,
            _ => return Err(eyre!("Expected an image crop action")),
        };
        validate_box(pixels)?;
        let [right, bottom] = pixels.end();
        // Allow only roundoff from mapping a handle back to the far edge.
        ensure!(
            pixels.x >= 0.
                && pixels.y >= 0.
                && right <= w + 8. * f64::EPSILON * w
                && bottom <= h + 8. * f64::EPSILON * h,
            "Crop must fit inside the original {w} × {h} image"
        );
        pixels.width = pixels.width.min(w - pixels.x);
        pixels.height = pixels.height.min(h - pixels.y);
        let [[u, v], [r, t]] = item.uv;
        let mut uv = [
            [pixels.x / w, pixels.y / h],
            [
                (pixels.x / w + pixels.width / w).min(1.),
                (pixels.y / h + pixels.height / h).min(1.),
            ],
        ];
        let [first, last] = &mut uv;
        ensure!(
            first[0] < last[0] && first[1] < last[1],
            "Crop is too small to represent"
        );
        if u > r {
            std::mem::swap(&mut first[0], &mut last[0]);
        }
        if v > t {
            std::mem::swap(&mut first[1], &mut last[1]);
        }
        let frame = item.bounds;
        // Repeating an absolute command should never advance history. The
        // width recovered from two texture coordinates can differ by one
        // rounding step even when the original source rectangle is identical.
        let pan = matches!(action, CanvasAction::PanCrop { .. });
        if pixels == old
            || uv == item.uv
            || (pan && pixels.x / w == u.min(r) && pixels.y / h == v.min(t))
        {
            return Ok(Self {
                source,
                pixels: old,
                bounds: frame,
                uv: item.uv,
            });
        }
        let bounds = if pan {
            // Dragging the image itself slides pixels under a fixed window.
            frame
        } else {
            // Dragging a handle leaves each retained pixel in place. Compute
            // the new center in the old frame before rotating about its center.
            let [cx, cy] = pixels.center();
            let [x, y] = item.rotate(
                [
                    frame.x + (cx / w - u) / (r - u) * frame.width,
                    frame.y + (cy / h - v) / (t - v) * frame.height,
                ],
                false,
            );
            let width = frame.width * (pixels.width / old.width);
            let height = frame.height * (pixels.height / old.height);
            CanvasRect {
                x: x - width / 2.,
                y: y - height / 2.,
                width,
                height,
            }
        };
        validate_box(bounds)?;
        Ok(Self {
            source,
            pixels,
            bounds,
            uv,
        })
    }

    pub fn bounds(self) -> CanvasRect {
        self.bounds
    }

    pub(super) fn changes(self, item: &CanvasElement) -> bool {
        item.bounds != self.bounds || item.uv != self.uv
    }

    pub fn preview(self, item: &CanvasElement) -> CanvasElement {
        CanvasElement {
            bounds: self.bounds,
            uv: self.uv,
            ..item.clone()
        }
    }

    pub(super) fn write(self, fields: &mut SceneFields) -> Result<()> {
        let [w, h] = self.source.map(f64::from);
        let p = self.pixels;
        let mut crop = non_null(fields, "crop")
            .map(facet_json::from_str::<SceneFields>)
            .transpose()?
            .unwrap_or_default();
        for (key, n) in [
            ("naturalWidth", w),
            ("naturalHeight", h),
            ("x", p.x),
            ("y", p.y),
            ("width", p.width),
            ("height", p.height),
        ] {
            set(&mut crop, key, &n)?;
        }
        // Keep any unknown nested metadata, even when uncropping. Standard
        // full-image crops are represented by null in portable Excalidraw.
        let clear = p == CanvasRect::between([0., 0.], [w, h]) && crop.len() == 6;
        set(fields, "crop", &(!clear).then_some(crop))
    }
}

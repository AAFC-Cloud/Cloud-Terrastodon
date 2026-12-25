use super::canvas_textures::CanvasTextures;
use eframe::egui::Rect;
use eframe::egui::pos2;
use std::ops::Range;

/// One horizontal part of a texture. Destination rows never overlap. The
/// sampled rows extend one texel either way so bilinear filtering sees the
/// same neighboring pixels as a single continuous texture.
pub(super) struct CanvasTextureBand {
    visible: Range<usize>,
    pub sampled: Range<usize>,
    height: usize,
}

impl CanvasTextureBand {
    // At least one row and its two overlapping neighbors must fit in a frame.
    pub const MAX_WIDTH: usize = CanvasTextures::PER_FRAME / (4 * 3);

    fn rows([width, height]: [usize; 2]) -> usize {
        let limit = CanvasTextures::PER_FRAME / (4 * width);
        if height <= limit {
            height
        } else {
            // The image level is already limited by the GPU's texture side.
            limit.saturating_sub(2).max(1)
        }
    }

    pub fn split(size: [usize; 2]) -> impl Iterator<Item = Self> {
        let height = size[1];
        let rows = Self::rows(size);
        (0..height).step_by(rows).map(move |start| {
            let end = (start + rows).min(height);
            Self {
                visible: start..end,
                sampled: start.saturating_sub(1)..(end + 1).min(height),
                height,
            }
        })
    }

    /// Each interior boundary adds two rows to the total memory footprint.
    pub fn bytes(size: [usize; 2]) -> usize {
        let [width, height] = size;
        let internal = height.div_ceil(Self::rows(size)) - 1;
        width * 4 * (height + 2 * internal)
    }

    /// Intersect in source space before rotating around the original image.
    /// The source endpoints can be reversed on either axis for a mirror.
    pub fn project(&self, dest: Rect, [[u, v], [r, t]]: [[f64; 2]; 2]) -> Option<(Rect, Rect)> {
        let y0 = v * self.height as f64;
        let y1 = t * self.height as f64;
        let lo = y0.min(y1).max(self.visible.start as f64);
        let hi = y0.max(y1).min(self.visible.end as f64);
        if hi <= lo {
            return None;
        }
        let (a, b) = if y0 < y1 { (lo, hi) } else { (hi, lo) };
        let y = |row: f64| dest.top() + dest.height() * ((row - y0) / (y1 - y0)) as f32;
        let uv = |row: f64| ((row - self.sampled.start as f64) / self.sampled.len() as f64) as f32;
        Some((
            Rect::from_min_max(pos2(dest.left(), y(a)), pos2(dest.right(), y(b))),
            Rect::from_min_max(pos2(u as f32, uv(a)), pos2(r as f32, uv(b))),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiling_accounts_for_all_and_only_the_border_rows() {
        for size in [
            [1, 1],
            [4096, 512],
            [4096, 513],
            [3840, 2160],
            [4096, 4096],
            [1200, 3072],
        ] {
            let mut next = 0;
            let mut total = 0;
            for part in CanvasTextureBand::split(size) {
                let bytes = part.sampled.len() * size[0] * 4;
                assert!(bytes <= CanvasTextures::PER_FRAME);
                assert_eq!(part.visible.start, next);
                assert_eq!(part.sampled.start, next.saturating_sub(1));
                next = part.visible.end;
                assert_eq!(part.sampled.end, (next + 1).min(size[1]));
                total += bytes;
            }
            assert_eq!(next, size[1]);
            assert_eq!(total, CanvasTextureBand::bytes(size));
        }
    }

    #[test]
    fn clipped_and_mirrored_bands_share_edges_and_reproduce_source_uvs() {
        let size = [3840, 2160];
        let rect = Rect::from_min_max(pos2(-1.5, 27.25), pos2(138.25, 900.125));
        for (v, t) in [
            (0., 1.),
            (0.09, 0.95),
            (0.85, 0.13),
            (0.412, 0.413),
            (1., 0.),
        ] {
            let mut pieces = CanvasTextureBand::split(size)
                .filter_map(|band| {
                    let (region, tex) = band.project(rect, [[0.92, v], [0.18, t]])?;
                    assert_eq!((tex.left(), tex.right()), (0.92, 0.18));
                    for (y, sample) in [(region.top(), tex.top()), (region.bottom(), tex.bottom())]
                    {
                        let row = band.sampled.start as f64
                            + f64::from(sample) * band.sampled.len() as f64;
                        let expected = v + (t - v) * f64::from((y - rect.top()) / rect.height());
                        assert!((row / size[1] as f64 - expected).abs() < 1e-6);
                    }
                    Some(region)
                })
                .collect::<Vec<_>>();
            pieces.sort_by(|a, b| a.top().total_cmp(&b.top()));
            assert_eq!(pieces[0].top(), rect.top());
            for pair in pieces.windows(2) {
                assert_eq!(pair[0].bottom(), pair[1].top());
            }
            assert_eq!(pieces.last().unwrap().bottom(), rect.bottom());
        }
    }
}

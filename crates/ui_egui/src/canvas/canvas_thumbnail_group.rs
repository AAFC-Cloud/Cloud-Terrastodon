use super::canvas_texture_demand::CanvasTextureDemand;
use super::canvas_thumbnail_layout::CanvasThumbnailLayout;

/// Count neighboring images at the same requested scale, independently of
/// decode order. The display aspect is only a hint. Cropping or stretching
/// can give the decoded pixels a different aspect.
#[derive(Default)]
pub(super) struct CanvasThumbnailGroup {
    // The count and both aspect extrema describe exactly the same members.
    count: usize,
    widest: f64,
    tallest: f64,
}

impl CanvasThumbnailGroup {
    const MIN_IMAGES: usize = 16;

    // Hold the longest side of the backing texture close to 1024 pixels,
    // even on a display that requests twice as many pixels per thumbnail.
    fn columns(side: u32) -> usize {
        if side <= 64 { 16 } else { 8 }
    }

    pub fn key(demand: &CanvasTextureDemand) -> (usize, u32) {
        let columns = Self::columns(demand.side);
        (demand.ordinal / (columns * columns), demand.side)
    }

    pub fn include(&mut self, demand: &CanvasTextureDemand) {
        self.count += 1;
        let [w, h] = demand.display;
        self.widest = self.widest.max(w / h);
        self.tallest = self.tallest.max(h / w);
    }

    pub fn layout(
        &self,
        (group, side): (usize, u32),
        previous: Option<&Self>,
        [w, h]: [usize; 2],
    ) -> CanvasThumbnailLayout {
        let columns = Self::columns(side);
        // Continue a full homogeneous page when a paste burst crosses
        // its boundary one image at a time. Reuse also works for a smaller
        // group that would no longer justify a new page.
        let slots = if self.count >= Self::MIN_IMAGES {
            self.count.next_power_of_two()
        } else if previous.is_some_and(|p| p.count == columns * columns) {
            columns
        } else {
            0
        };

        // Size the cell from actual pixels. Never upscale a small native
        // image to its display size. Mixed shapes share the square stride.
        let long = w.max(h).next_power_of_two();
        let short = (long * 9).div_ceil(16);
        let stride = if h <= short && (self.tallest * long as f64).round() <= short as f64 {
            [long, short]
        } else if w <= short && (self.widest * long as f64).round() <= short as f64 {
            [short, long]
        } else {
            [long; 2]
        };
        CanvasThumbnailLayout {
            group,
            columns,
            cell: stride.map(|n| n + 2),
            rows: slots.div_ceil(columns),
        }
    }
}

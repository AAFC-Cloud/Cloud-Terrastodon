use super::canvas_resident::CanvasResident;
use super::canvas_texture_demand::CanvasTextureDemand;
use super::canvas_thumbnail_layout::CanvasThumbnailLayout;

/// Count neighboring images that can share a physical thumbnail page.
/// The native dimensions and display aspect are hints. The arriving
/// pixels determine the actual cell and are checked before every upload.
#[derive(Default)]
pub(super) struct CanvasThumbnailGroup {
    // The count and both aspect extrema describe exactly the same members.
    count: usize,
    // Only jobs still waiting for pixels in this pass can use new slots.
    // Old, offscreen or unrelated pages must not change this estimate.
    remaining: usize,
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

    pub fn key(ordinal: usize, side: u32) -> (usize, u32) {
        let columns = Self::columns(side);
        (ordinal / (columns * columns), side)
    }

    pub fn full(&self, side: u32) -> bool {
        self.count == Self::columns(side).pow(2)
    }

    pub fn include(&mut self, demand: &CanvasTextureDemand, loaded: Option<&CanvasResident>) {
        self.count += 1;
        if loaded.is_none_or(|image| !image.sufficient(demand.side, demand.shrink)) {
            self.remaining += 1;
        }
        let [w, h] = demand
            .raster_size
            .map_or(demand.display, |size| size.map(f64::from));
        self.widest = self.widest.max(w / h);
        self.tallest = self.tallest.max(h / w);
    }

    pub fn layout(
        &mut self,
        (group, side): (usize, u32),
        continuation: bool,
        [w, h]: [usize; 2],
    ) -> CanvasThumbnailLayout {
        let columns = Self::columns(side);
        // Continue a full homogeneous page when a paste burst crosses
        // its boundary one image at a time. Reuse also works for a smaller
        // group that would no longer justify a new page.
        let slots = if self.count >= Self::MIN_IMAGES || continuation {
            self.remaining
        } else {
            0
        };
        // There is one attempt per source and pass. A deferred image will
        // be counted again when the next set of visible panes is planned.
        self.remaining = self.remaining.saturating_sub(1);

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

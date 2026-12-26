use super::canvas_resident::CanvasResident;
use super::canvas_texture_demand::CanvasTextureDemand;
use super::canvas_textures::CanvasTextures;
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
    queued_pastes: usize,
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
        (ordinal / Self::capacity(side), side)
    }

    pub fn capacity(side: u32) -> usize {
        Self::columns(side).pow(2)
    }

    pub fn short(&self) -> bool {
        self.count < Self::MIN_IMAGES
    }

    pub fn include(&mut self, demand: &CanvasTextureDemand, loaded: Option<&CanvasResident>) {
        self.count += 1;
        if loaded.is_none_or(|image| !image.sufficient(demand.side, demand.shrink)) {
            self.remaining += 1;
            self.queued_pastes = self.queued_pastes.max(demand.queued_pastes);
        }
        let [w, h] = demand
            .raster_size
            .map_or(demand.display, |size| size.map(f64::from));
        self.widest = self.widest.max(w / h);
        self.tallest = self.tallest.max(h / w);
    }

    pub fn needs_more_slots(&self, layout: &CanvasThumbnailLayout) -> bool {
        self.remaining > layout.capacity()
    }

    pub fn assigned(&mut self) {
        // A deferred tile still needs a slot. Only publication removes it
        // from the outstanding count for this pass.
        self.remaining = self.remaining.saturating_sub(1);
    }

    pub fn started_page(&mut self) {
        // Filling an existing slot or using a dedicated texture hasn't
        // spent the room for future arrivals on the next page.
        self.queued_pastes = 0;
    }

    pub fn layout(
        &self,
        (group, side): (usize, u32),
        continuation: bool,
        [w, h]: [usize; 2],
        max_side: usize,
    ) -> Option<CanvasThumbnailLayout> {
        let columns = Self::columns(side);
        // Continue a full homogeneous page when a paste burst crosses
        // its boundary one image at a time. Reuse also works for a smaller
        // group that would no longer justify a new page.
        let slots = if !self.short() || continuation {
            // A queue can outlive this pass and future images may differ.
            // Reserve at most one doubling within this page, once per pass.
            let ahead = self
                .queued_pastes
                .min(self.count)
                .min(Self::capacity(side) - self.count);
            self.remaining + ahead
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
        CanvasThumbnailLayout::with_limits(
            group,
            columns,
            stride.map(|n| n + 2),
            slots,
            max_side,
            CanvasTextures::PER_FRAME,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deferred_thumbnail_still_needs_a_slot_this_pass() {
        let mut group = CanvasThumbnailGroup {
            count: 17,
            remaining: 17,
            ..Default::default()
        };
        let rows = |group: &CanvasThumbnailGroup| {
            group.layout((0, 64), false, [64, 36], 2048).unwrap().rows
        };
        assert_eq!(rows(&group), 2);
        assert_eq!(rows(&group), 2);
        group.assigned();
        assert_eq!(rows(&group), 1);
    }

    #[test]
    fn only_a_live_paste_queue_can_grow_a_partial_page() {
        let rows = |count, remaining, queued_pastes| {
            let mut group = CanvasThumbnailGroup {
                count,
                remaining,
                queued_pastes,
                ..Default::default()
            };
            let first = group.layout((0, 64), false, [64, 36], 2048).unwrap().rows;
            group.started_page();
            group.assigned();
            (
                first,
                group.layout((0, 64), false, [64, 36], 2048).unwrap().rows,
            )
        };
        assert_eq!(rows(16, 2, 0), (1, 1));
        assert_eq!(rows(16, 2, 2), (1, 1));
        assert_eq!(rows(16, 2, 1024), (2, 1));
        assert_eq!(rows(144, 128, 0), (8, 8));
        assert_eq!(rows(255, 2, usize::MAX), (1, 1));
        assert_eq!(rows(256, 256, usize::MAX), (16, 16));
    }
}

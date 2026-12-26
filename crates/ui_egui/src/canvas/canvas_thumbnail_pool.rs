use super::canvas_resident::CanvasResident;
use super::canvas_texture_sheet::CanvasTextureSheet;
use super::canvas_textures::CanvasTextures;
use eframe::egui::ColorImage;
use eframe::egui::Context;

/// Pages share one allocation budget across panes. A saturated pool can
/// still accept new thumbnails into slots released by a previous frame.
pub(super) struct CanvasThumbnailPool {
    pages: Vec<CanvasTextureSheet>,
    limit: usize,
    bytes: usize,
}

impl Default for CanvasThumbnailPool {
    fn default() -> Self {
        Self::new(CanvasTextures::BUDGET / 8)
    }
}

impl CanvasThumbnailPool {
    pub fn new(limit: usize) -> Self {
        Self {
            pages: Vec::new(),
            limit,
            bytes: 0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn available(&self) -> usize {
        self.limit - self.bytes
    }

    /// Return the allocation released now that the previous frame is done.
    pub fn collect(&mut self) -> usize {
        let before = self.bytes;
        self.pages.retain_mut(|page| {
            if page.collect() {
                true
            } else {
                self.bytes -= page.bytes();
                false
            }
        });
        before - self.bytes
    }

    /// Reuse is always preferable to booking another sheet. Count only
    /// compatible pages when growing a group as new images are pasted.
    pub fn reuse(
        &mut self,
        cell: [usize; 2],
        ordinal: usize,
        image: &ColorImage,
        level: &mut CanvasResident,
    ) -> bool {
        self.pages
            .iter_mut()
            .any(|page| page.matches(cell, ordinal) && page.upload(image, level))
    }

    pub fn rows(&self, cell: [usize; 2], ordinal: usize, count: usize) -> usize {
        let occupied: usize = self
            .pages
            .iter()
            .filter(|page| page.matches(cell, ordinal))
            .map(CanvasTextureSheet::capacity)
            .sum();
        let desired = count.next_power_of_two();
        // A newly visible drawing can reuse the same ordinals as an
        // unrelated warm grid. Those slots will be reclaimed under pressure.
        let slots = if occupied < desired {
            desired - occupied
        } else {
            desired
        };
        slots.div_ceil(CanvasTextureSheet::ROW)
    }

    pub fn start_page(
        &mut self,
        ctx: &Context,
        ordinal: usize,
        rows: usize,
        image: &ColorImage,
        level: &mut CanvasResident,
    ) -> Option<usize> {
        let cell = CanvasTextureSheet::cell(image.size)?;
        let allocation = CanvasTextureSheet::allocation(cell, rows);
        if allocation > self.available() {
            return None;
        }
        let mut page = CanvasTextureSheet::new(ctx, cell, ordinal, rows)?;
        if !page.upload(image, level) {
            return None;
        }
        self.pages.push(page);
        self.bytes += allocation;
        Some(allocation)
    }
}

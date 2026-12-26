use super::canvas_texture_sheet::CanvasTextureSheet;
use super::canvas_textures::CanvasTextures;
use eframe::egui::Context;

/// Pages share one allocation budget across panes. A saturated pool can
/// still accept new thumbnails into slots released by a previous frame.
pub(super) struct CanvasThumbnailPool {
    pages: Vec<CanvasTextureSheet>,
    limit: usize,
    pub bytes: usize,
    pub reclaim: bool,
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
            reclaim: false,
        }
    }

    /// Return the allocation released now that the previous frame is done.
    pub fn collect(&mut self) -> usize {
        let before = self.bytes;
        self.pages.retain_mut(|page| {
            if page.collect() {
                true
            } else {
                self.bytes -= page.bytes;
                false
            }
        });
        before - self.bytes
    }

    /// Reusing a slot incurs only the tile upload. Consult the texture plan
    /// for a new page only when there is still room in the pool.
    pub fn acquire(
        &mut self,
        ctx: &Context,
        cell: [usize; 2],
        ordinal: usize,
        admit: impl FnOnce(usize) -> bool,
    ) -> Option<(&mut CanvasTextureSheet, usize)> {
        if let Some(i) = self.pages.iter().position(|p| p.accepts(cell, ordinal)) {
            return Some((&mut self.pages[i], 0));
        }
        let allocation = CanvasTextureSheet::allocation(cell);
        if allocation > self.limit - self.bytes {
            self.reclaim = self.bytes > 0;
            return None;
        }
        if !admit(allocation) {
            return None;
        }
        let page = CanvasTextureSheet::new(ctx, cell, ordinal)?;
        self.pages.push(page);
        self.bytes += allocation;
        Some((self.pages.last_mut()?, allocation))
    }
}

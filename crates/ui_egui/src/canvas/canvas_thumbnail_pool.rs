use super::canvas_resident::CanvasResident;
use super::canvas_texture_sheet::CanvasTextureSheet;
use super::canvas_textures::CanvasTextures;
use super::canvas_thumbnail_layout::CanvasThumbnailLayout;
use super::canvas_thumbnail_upload::CanvasThumbnailUpload;
use eframe::egui::ColorImage;
use eframe::egui::Context;

/// Pages share one allocation budget across panes. A saturated pool can
/// still accept new thumbnails into slots released by a previous frame.
pub(super) struct CanvasThumbnailPool {
    pages: Vec<CanvasTextureSheet>,
    limit: usize,
    // Sum of all allocated pages, including their vacant slots, at most limit.
    bytes: usize,
}

impl Default for CanvasThumbnailPool {
    fn default() -> Self {
        // 1,024 previews at 128 × 72 with gutters need 37.6 MiB.
        // All pages also count towards the shared working set.
        Self::new(CanvasTextures::BUDGET * 3 / 8)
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

    pub fn enabled(&self) -> bool {
        self.limit > 0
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
                self.bytes -= page.layout().bytes();
                false
            }
        });
        before - self.bytes
    }

    /// Submit each new texture once, with all its ready tiles included.
    pub fn flush(&mut self) {
        for page in &mut self.pages {
            page.flush();
        }
    }

    pub fn reuse(
        &mut self,
        layout: CanvasThumbnailLayout,
        image: &ColorImage,
        level: &mut CanvasResident,
        remaining: usize,
    ) -> Option<CanvasThumbnailUpload> {
        let page = self
            .pages
            .iter_mut()
            .find(|page| page.layout().compatible(&layout) && page.has_space())?;
        let cost = page.upload_bytes(image.size);
        if cost > remaining {
            return Some(CanvasThumbnailUpload::Defer);
        }
        page.upload(image, level)
            .then_some(CanvasThumbnailUpload::Packed(cost))
    }

    /// Grow a group only as far as needed. A new drawing can have the same
    /// ordinals as an unrelated warm grid. Those slots yield under pressure.
    pub fn additional_page(
        &self,
        mut layout: CanvasThumbnailLayout,
        max_side: usize,
    ) -> Option<CanvasThumbnailLayout> {
        let occupied: usize = self
            .pages
            .iter()
            .filter(|page| page.layout().compatible(&layout))
            .map(|page| page.layout().rows)
            .sum();
        if occupied < layout.rows {
            layout.rows -= occupied;
        }
        (layout.rows > 0 && layout.size().iter().all(|&n| n <= max_side)).then_some(layout)
    }

    pub fn start_page(
        &mut self,
        ctx: &Context,
        layout: CanvasThumbnailLayout,
        image: &ColorImage,
        level: &mut CanvasResident,
    ) -> bool {
        debug_assert!(layout.bytes() <= self.available());
        let mut page = CanvasTextureSheet::new(ctx, layout);
        if !page.upload(image, level) {
            return false;
        }
        self.pages.push(page);
        self.bytes += layout.bytes();
        true
    }
}

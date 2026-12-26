/// Physical arrangement of a page including a one-texel gutter on each
/// side of each image. A layout with zero rows may only reuse an old page.
#[derive(Clone, Copy)]
pub(super) struct CanvasThumbnailLayout {
    pub group: usize,
    pub cell: [usize; 2],
    pub columns: usize,
    pub rows: usize,
}

impl CanvasThumbnailLayout {
    pub const MAX_SIDE: usize = 128;

    pub fn compatible(&self, other: &Self) -> bool {
        self.group == other.group && self.columns == other.columns && self.cell == other.cell
    }

    /// Device limits include gutters. Reduce cells per page without
    /// resizing their contents. Use the full upload budget, independent
    /// of how much another page has already spent during this pass.
    pub fn with_limits(
        group: usize,
        preferred_columns: usize,
        cell: [usize; 2],
        slots: usize,
        max_side: usize,
        budget: usize,
    ) -> Option<Self> {
        let [width, height] = cell;
        let cells = budget / (width * height * 4);
        let columns = preferred_columns.min(max_side / width).min(cells);
        if columns == 0 || height > max_side {
            return None;
        }
        let rows = slots
            .div_ceil(columns)
            .min(max_side / height)
            .min(cells / columns);
        Some(Self {
            group,
            cell,
            columns,
            rows,
        })
    }

    /// Preserve the slot stride and number of columns used for reuse.
    /// A tight pool can still supply a smaller page with complete rows.
    pub fn limit_rows(&mut self, available: usize) {
        let row = self.columns * self.cell[0] * self.cell[1] * 4;
        self.rows = self.rows.min(available / row);
    }

    pub fn capacity(&self) -> usize {
        self.rows * self.columns
    }

    pub fn size(&self) -> [usize; 2] {
        [self.cell[0] * self.columns, self.cell[1] * self.rows]
    }

    pub fn bytes(&self) -> usize {
        let [w, h] = self.size();
        w * h * 4
    }

    pub fn fits(&self, [w, h]: [usize; 2]) -> bool {
        w > 0 && h > 0 && w + 2 <= self.cell[0] && h + 2 <= self.cell[1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gutters_and_budget_limit_page_dimensions_without_shrinking_pixels() {
        let layout = |slots, limit, budget| {
            CanvasThumbnailLayout::with_limits(0, 16, [66, 38], slots, limit, budget)
        };
        let device = layout(256, 1024, usize::MAX).unwrap();
        assert_eq!(device.size(), [990, 684]);
        assert!(device.capacity() >= 256 && device.fits([64, 36]));
        let small = layout(256, 512, usize::MAX).unwrap();
        assert_eq!(small.size(), [462, 494]);
        let row = 16 * 66 * 38 * 4;
        let limited = layout(256, 2048, 3 * row - 1).unwrap();
        assert_eq!(limited.bytes(), 2 * row);
        assert!(layout(256, 65, usize::MAX).is_none());
        assert!(layout(256, 2048, 66 * 38 * 4 - 1).is_none());
        assert_eq!(layout(1, 512, usize::MAX).unwrap().rows, 1);
        let sparse = layout(0, 512, usize::MAX).unwrap();
        assert!(small.compatible(&sparse));
        assert_eq!(sparse.bytes(), 0);
    }
}

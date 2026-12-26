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

    pub fn can_allocate(&self, max_side: usize) -> bool {
        self.rows > 0 && self.size().iter().all(|&n| n <= max_side)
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

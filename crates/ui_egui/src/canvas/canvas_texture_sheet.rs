use super::canvas_resident::CanvasResident;
use eframe::egui::Color32;
use eframe::egui::ColorImage;
use eframe::egui::Context;
use eframe::egui::Rect;
use eframe::egui::TextureHandle;
use eframe::egui::TextureOptions;
use eframe::egui::pos2;
use std::sync::Arc;
use std::sync::Weak;

/// egui can submit consecutive thumbnails in one mesh when they share a
/// texture. Group neighbors in drawing order, regardless of worker completion
/// order. The regular per-image path remains available at any level or load.
pub(super) struct CanvasTextureSheet {
    texture: TextureHandle,
    group: usize,
    cell: [usize; 2],
    free: Vec<usize>,
    // A resident retains the UV rectangle while the slot is occupied.
    live: Vec<(usize, Weak<Rect>)>,
    rows: usize,
}

impl CanvasTextureSheet {
    // A 16x16 page of 64px square tiles with gutters fits in a single
    // upload pass. Wait for at least a row of images before booking one.
    pub const ROW: usize = 16;
    pub const SLOTS: usize = Self::ROW * Self::ROW;
    pub const SIDE: usize = 64;

    pub fn cell([width, height]: [usize; 2]) -> Option<[usize; 2]> {
        let side = width.max(height);
        if side > Self::SIDE || width.min(height) == 0 {
            return None;
        }
        // A few compatible strides cover odd-sized crops and thumbnails.
        // Preserve the compact footprint of 16:9 landscape or portrait grids.
        let side = side.next_power_of_two();
        let short = (side * 9).div_ceil(16);
        let cell = if height <= short {
            [side, short]
        } else if width <= short {
            [short, side]
        } else {
            [side; 2]
        };
        Some(cell.map(|n| n + 2))
    }

    pub fn upload_bytes([w, h]: [usize; 2]) -> usize {
        (w + 2) * (h + 2) * 4
    }

    pub fn allocation([w, h]: [usize; 2], rows: usize) -> usize {
        w * h * 4 * Self::ROW * rows
    }

    pub fn bytes(&self) -> usize {
        Self::allocation(self.cell, self.rows)
    }

    pub fn new(ctx: &Context, cell: [usize; 2], ordinal: usize, rows: usize) -> Option<Self> {
        if !(1..=Self::ROW).contains(&rows) {
            return None;
        }
        let size = [cell[0] * Self::ROW, cell[1] * rows];
        if size.into_iter().max()? > ctx.input(|i| i.max_texture_side) {
            return None;
        }
        let texture = ctx.load_texture(
            "canvas-thumbnail-sheet",
            ColorImage::filled(size, Color32::TRANSPARENT),
            TextureOptions::LINEAR,
        );
        Some(Self {
            texture,
            group: ordinal / Self::SLOTS,
            cell,
            free: (0..rows * Self::ROW).rev().collect(),
            live: Vec::new(),
            rows,
        })
    }

    pub fn matches(&self, cell: [usize; 2], ordinal: usize) -> bool {
        self.group == ordinal / Self::SLOTS && self.cell == cell
    }

    pub fn capacity(&self) -> usize {
        Self::ROW * self.rows
    }

    /// Recycle only at the next root frame. A level retired during a pass
    /// may still be referenced by draw commands from a previous pane.
    pub fn collect(&mut self) -> bool {
        self.live.retain(|(index, uv)| {
            if uv.strong_count() > 0 {
                true
            } else {
                self.free.push(*index);
                false
            }
        });
        !self.live.is_empty()
    }

    pub fn upload(&mut self, image: &ColorImage, level: &mut CanvasResident) -> bool {
        debug_assert_eq!(Self::cell(image.size), Some(self.cell));
        let Some(index) = self.free.pop() else {
            return false;
        };
        let [w, h] = image.size;
        let [dx, dy] = self.cell;
        let [x, y] = [(index % Self::ROW) * dx, (index / Self::ROW) * dy];
        // Repeat edge texels so bilinear filtering at a fractional zoom,
        // rotation or crop cannot sample a neighboring image.
        let patch = [w + 2, h + 2];
        let mut padded = Vec::with_capacity(patch[0] * patch[1]);
        for row in [0].into_iter().chain(0..h).chain([h - 1]) {
            let source = &image.pixels[row * w..(row + 1) * w];
            padded.push(source[0]);
            padded.extend_from_slice(source);
            padded.push(source[w - 1]);
        }
        self.texture.set_partial(
            [x, y],
            ColorImage::new(patch, padded),
            TextureOptions::LINEAR,
        );
        let corner = |u: usize, v: usize| {
            pos2(
                (x + 1 + u) as f32 / (dx * Self::ROW) as f32,
                (y + 1 + v) as f32 / (dy * self.rows) as f32,
            )
        };
        let uv = Arc::new(Rect::from_min_max(corner(0, 0), corner(w, h)));
        self.live.push((index, Arc::downgrade(&uv)));
        level.sheet = Some(uv);
        // The cache charges the whole sheet once, including free slots.
        level.handles.push(self.texture.clone());
        true
    }
}

#[test]
fn adjacent_slots_keep_their_borders_and_their_own_transformed_samples() {
    use eframe::egui::Shape;
    use eframe::egui::epaint::ImageData;
    use eframe::egui::vec2;
    use std::f64::consts::FRAC_PI_2;

    let ctx = Context::default();
    let mut sheet = CanvasTextureSheet::new(&ctx, [4; 2], 0, 1).unwrap();
    let mut first = CanvasResident::new(2, [2; 2], None);
    let blank = ColorImage::filled([2; 2], Color32::BLACK);
    assert!(sheet.upload(&blank, &mut first));
    let mut second = CanvasResident::new(2, [2; 2], None);
    let colors = [
        Color32::RED,
        Color32::GREEN,
        Color32::BLUE,
        Color32::TRANSPARENT,
    ];
    assert!(sheet.upload(&ColorImage::new([2; 2], colors.to_vec()), &mut second));
    let previous = *first.sheet.as_deref().unwrap();
    drop(first);
    let mut third = CanvasResident::new(2, [2; 2], None);
    assert!(sheet.upload(&blank, &mut third));
    assert_ne!(third.sheet.as_deref(), Some(&previous));

    let id = sheet.texture.id();
    let rect = Rect::from_center_size(pos2(50., 50.), vec2(20., 10.));
    let mut output = ctx.run_ui(Default::default(), |ui| {
        // Crop the top right quarter, flip both axes, then turn clockwise.
        second.paint(ui.painter(), rect, [[1., 0.5], [0.5, 0.]], FRAC_PI_2, 1.);
    });
    let delta = output.textures_delta.set[&id]
        .iter()
        .find(|d| d.pos == Some([4, 0]))
        .unwrap();
    let ImageData::Color(patch) = &delta.image;
    assert_eq!(patch.size, [4; 2]);
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(patch[(x, y)], colors[(y / 2) * 2 + x / 2]);
        }
    }
    output.textures_delta.clear();
    let mesh = output
        .shapes
        .iter()
        .find_map(|clip| match &clip.shape {
            Shape::Mesh(m) if m.texture_id == id => Some(m),
            _ => None,
        })
        .unwrap();
    for (pos, sample) in [
        (pos2(55., 40.), pos2(7., 2.)),
        (pos2(55., 60.), pos2(6., 2.)),
        (pos2(45., 40.), pos2(7., 1.)),
        (pos2(45., 60.), pos2(6., 1.)),
    ] {
        assert!(mesh.vertices.iter().any(|vertex| {
            vertex.pos.distance(pos) < 0.01
                && (vertex.uv.to_vec2() * vec2(64., 4.))
                    .to_pos2()
                    .distance(sample)
                    < 0.001
        }));
    }
    assert!(sheet.collect());
    let mut next = CanvasResident::new(2, [2; 2], None);
    assert!(sheet.upload(&blank, &mut next));
    assert_eq!(next.sheet.as_deref(), Some(&previous));
    drop((second, third, next));
    assert!(!sheet.collect());
}

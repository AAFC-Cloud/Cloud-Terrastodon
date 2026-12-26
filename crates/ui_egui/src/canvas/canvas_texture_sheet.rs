use super::canvas_resident::CanvasResident;
use super::canvas_thumbnail_layout::CanvasThumbnailLayout;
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
    // Until the pass ends the entire allocation is pending. Tiles can be
    // copied straight into it without submitting additional texture deltas.
    initial: Option<ColorImage>,
    // Every slot index and UV must refer to this immutable allocation.
    layout: CanvasThumbnailLayout,
    free: Vec<usize>,
    // A resident retains the UV rectangle while the slot is occupied.
    live: Vec<(usize, Weak<Rect>)>,
}

impl CanvasTextureSheet {
    pub fn layout(&self) -> CanvasThumbnailLayout {
        self.layout
    }

    pub fn has_space(&self) -> bool {
        !self.free.is_empty()
    }

    pub fn upload_bytes(&self, [w, h]: [usize; 2]) -> usize {
        if self.initial.is_some() {
            0
        } else {
            (w + 2) * (h + 2) * 4
        }
    }

    pub fn flush(&mut self) {
        if let Some(pixels) = self.initial.take() {
            self.texture.set(pixels, TextureOptions::LINEAR);
        }
    }

    pub fn new(ctx: &Context, layout: CanvasThumbnailLayout) -> Self {
        // Reserve the handle now so residents can share it. epaint replaces
        // all pending updates for this id on a full set in the same pass.
        let texture = ctx.load_texture(
            "canvas-thumbnail-sheet",
            ColorImage::filled([1; 2], Color32::TRANSPARENT),
            TextureOptions::LINEAR,
        );
        // Repeat a blank scanline with bulk copies. Per-texel initialization
        // of a multi-megabyte page stalls the render thread in debug builds.
        let [width, height] = layout.size();
        let pixels = vec![Color32::TRANSPARENT; width].repeat(height);
        Self {
            texture,
            initial: Some(ColorImage::new([width, height], pixels)),
            layout,
            free: (0..layout.capacity()).rev().collect(),
            live: Vec::new(),
        }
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
        if !self.layout.fits(image.size) {
            return false;
        }
        let Some(index) = self.free.pop() else {
            return false;
        };
        let [w, h] = image.size;
        let [dx, dy] = self.layout.cell;
        let columns = self.layout.columns;
        let [x, y] = [(index % columns) * dx, (index / columns) * dy];
        // Repeat edge texels so bilinear filtering at a fractional zoom,
        // rotation or crop cannot sample a neighboring image.
        let [width, height] = self.layout.size();
        let patch = [w + 2, h + 2];
        let mut padded = Vec::new();
        if self.initial.is_none() {
            padded.reserve(patch[0] * patch[1]);
        }
        for (line, row) in [0].into_iter().chain(0..h).chain([h - 1]).enumerate() {
            let source = &image.pixels[row * w..(row + 1) * w];
            if let Some(page) = &mut self.initial {
                let start = (y + line) * width + x;
                let dest = &mut page.pixels[start..start + w + 2];
                dest[0] = source[0];
                dest[1..=w].copy_from_slice(source);
                dest[w + 1] = source[w - 1];
            } else {
                padded.push(source[0]);
                padded.extend_from_slice(source);
                padded.push(source[w - 1]);
            }
        }
        if !padded.is_empty() {
            self.texture.set_partial(
                [x, y],
                ColorImage::new(patch, padded),
                TextureOptions::LINEAR,
            );
        }
        let corner = |u: usize, v: usize| {
            pos2(
                (x + 1 + u) as f32 / width as f32,
                (y + 1 + v) as f32 / height as f32,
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
    let mut sheet = CanvasTextureSheet::new(
        &ctx,
        CanvasThumbnailLayout {
            group: 0,
            cell: [4; 2],
            columns: 16,
            rows: 1,
        },
    );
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

    sheet.flush();
    let id = sheet.texture.id();
    let rect = Rect::from_center_size(pos2(50., 50.), vec2(20., 10.));
    let mut output = ctx.run_ui(Default::default(), |ui| {
        // Crop the top right quarter, flip both axes, then turn clockwise.
        second.paint(ui.painter(), rect, [[1., 0.5], [0.5, 0.]], FRAC_PI_2, 1.);
    });
    let updates = output.textures_delta.set.remove(&id).unwrap();
    output.textures_delta.clear();
    assert_eq!(
        updates.len(),
        1,
        "new pages should send the ready tiles in a single upload"
    );
    assert_eq!(updates[0].pos, None);
    let ImageData::Color(page) = &updates[0].image;
    assert_eq!(page.size, [64, 4]);
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(page[(x, y)], Color32::BLACK);
            assert_eq!(page[(x + 4, y)], colors[(y / 2) * 2 + x / 2]);
            assert_eq!(page[(x + 8, y)], Color32::BLACK);
            assert_eq!(page[(x + 12, y)], Color32::TRANSPARENT);
        }
    }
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
    let mut later = ctx.run_ui(Default::default(), |_| {});
    let updates = later.textures_delta.set.remove(&id).unwrap();
    later.textures_delta.clear();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].pos, Some([0, 0]));
    let ImageData::Color(patch) = &updates[0].image;
    assert_eq!(patch.size, [4, 4]);
    assert!(patch.pixels.iter().all(|p| *p == Color32::BLACK));
    drop((second, third, next));
    assert!(!sheet.collect());
}

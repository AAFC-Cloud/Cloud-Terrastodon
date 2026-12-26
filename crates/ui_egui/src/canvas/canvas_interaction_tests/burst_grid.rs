use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Rect;
use eframe::egui::TextureId;
use eframe::egui::epaint::ClippedPrimitive;
use eframe::egui::epaint::Primitive;

/// The synthetic burst always keeps the whole contact sheet in view.
/// Identify individual placements by their world-space centers so replacing
/// a preview texture cannot disguise a missing frame.
pub(super) struct BurstGrid {
    columns: usize,
    last_paint: Vec<usize>,
    pub previewed: usize,
    pub meshes: usize,
}

impl BurstGrid {
    const DX: f64 = 808.;
    const DY: f64 = 460.;

    pub fn new(count: usize) -> Self {
        Self {
            columns: (count as f64).sqrt().ceil() as usize,
            last_paint: vec![0; count],
            previewed: 0,
            meshes: 0,
        }
    }

    pub fn zoom(&self) -> f64 {
        1. / self.columns as f64
    }

    pub fn position(&self, i: usize) -> [f64; 2] {
        [
            (i % self.columns) as f64 * Self::DX,
            (i / self.columns) as f64 * Self::DY,
        ]
    }

    pub fn center(&self, offset: f64) -> [f64; 2] {
        let rows = self.last_paint.len().div_ceil(self.columns);
        [
            (self.columns - 1) as f64 * Self::DX * 0.5 + offset,
            (rows - 1) as f64 * Self::DY * 0.5,
        ]
    }

    /// Count image geometry submitted to the renderer. A committed element,
    /// a cached texture and a loading placeholder do not establish a paint.
    pub fn observe(
        &mut self,
        primitives: &[ClippedPrimitive],
        area: Rect,
        view: CanvasViewport,
        frame: usize,
        saved: usize,
    ) -> usize {
        self.meshes = 0;
        for part in primitives {
            let Primitive::Mesh(mesh) = &part.primitive else {
                continue;
            };
            if mesh.texture_id == TextureId::default() || mesh.indices.is_empty() {
                continue;
            }
            // egui can combine adjacent images in one mesh. These
            // unrotated whole-sheet placements each contribute a quad.
            assert_eq!(mesh.indices.len() * 2, mesh.vertices.len() * 3);
            let mut painted = false;
            let (quads, remainder) = mesh.vertices.as_chunks::<4>();
            assert!(remainder.is_empty());
            for quad in quads {
                let mut bounds = Rect::NOTHING;
                for vertex in quad {
                    bounds.extend_with(vertex.pos);
                }
                let bounds = bounds.intersect(part.clip_rect).intersect(area);
                if !bounds.is_positive() {
                    continue;
                }
                let local = bounds.center() - area.min;
                let [x, y] = view.world([f64::from(local.x), f64::from(local.y)]);
                let column = (x / Self::DX).round() as usize;
                let row = (y / Self::DY).round() as usize;
                let index = row * self.columns + column;
                let [cx, cy] = self.position(index);
                assert!(
                    (x - cx).hypot(y - cy) * view.zoom < 1.,
                    "misplaced tile at {x},{y}"
                );
                if index >= saved && self.last_paint[index] == 0 {
                    self.previewed += 1;
                }
                self.last_paint[index] = frame;
                painted = true;
            }
            self.meshes += usize::from(painted);
        }
        let mut shown = 0;
        for (i, &last) in self.last_paint.iter().enumerate() {
            if last > 0 {
                assert_eq!(
                    last, frame,
                    "tile {i} vanished after frame {last}, {saved} saved"
                );
                shown += 1;
            }
        }
        shown
    }
}

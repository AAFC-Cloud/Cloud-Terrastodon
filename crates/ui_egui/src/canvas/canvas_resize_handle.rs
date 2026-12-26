use super::canvas_painter::CanvasPainter;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasElement;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasRect;
use eframe::egui::CursorIcon;
use eframe::egui::Modifiers;
use eframe::egui::Pos2;
use eframe::egui::Vec2;
use eyre::Result;

/// The corner grabbed on press stays fixed for the life of the gesture.
/// Recompute the rectangle from the original and the pointer displacement
/// so changing a modifier never compounds the previous frame's resize.
#[derive(Clone, Copy)]
pub(super) enum CanvasResizeHandle {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl CanvasResizeHandle {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    pub fn point(self, bounds: CanvasRect) -> [f64; 2] {
        let [right, bottom] = bounds.end();
        match self {
            Self::TopLeft => [bounds.x, bounds.y],
            Self::TopRight => [right, bounds.y],
            Self::BottomLeft => [bounds.x, bottom],
            Self::BottomRight => [right, bottom],
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::TopLeft => Self::BottomRight,
            Self::TopRight => Self::BottomLeft,
            Self::BottomLeft => Self::TopRight,
            Self::BottomRight => Self::TopLeft,
        }
    }

    pub fn cursor(self) -> CursorIcon {
        match self {
            Self::TopLeft | Self::BottomRight => CursorIcon::ResizeNwSe,
            Self::TopRight | Self::BottomLeft => CursorIcon::ResizeNeSw,
        }
    }

    pub fn at(surface: &CanvasPainter, item: &CanvasElement, pos: Pos2) -> Option<Self> {
        if item.angle != 0. || item.kind.is_path() {
            return None;
        }
        // At low zoom several handles can be within reach.
        Self::ALL
            .into_iter()
            .map(|h| (h, surface.pos(h.point(item.bounds)).distance(pos)))
            .filter(|(_, distance)| *distance <= 7.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(handle, _)| handle)
    }

    /// Images are proportional until Shift is pressed. See upstream
    /// [resizeElements](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/resizeElements.ts).
    pub fn resize(
        self,
        doc: &CanvasDocument,
        item: &CanvasElement,
        drag: Vec2,
        m: Modifiers,
    ) -> Result<CanvasRect> {
        if drag.length() <= 2. {
            return Ok(item.bounds);
        }
        let [x, y] = self.point(item.bounds);
        let at = [
            x + f64::from(drag.x) / doc.viewport.zoom,
            y + f64::from(drag.y) / doc.viewport.zoom,
        ];
        let anchor = if m.alt {
            item.bounds.center()
        } else {
            self.opposite().point(item.bounds)
        };
        // A zero displacement from the anchor has no sign. Keep the
        // grabbed side at equality, until the pointer actually crosses.
        let before = |axis: usize| {
            at[axis] < anchor[axis] || (at[axis] == anchor[axis] && [x, y][axis] < anchor[axis])
        };
        let sign = |axis| if before(axis) { -1. } else { 1. };
        let mut corner = at;
        if item.bounds.width > 0.
            && item.bounds.height > 0.
            && (m.shift != (item.kind == CanvasElementKind::Image))
        {
            let ratio = item.bounds.height / item.bounds.width;
            let dx = at[0] - anchor[0];
            let dy = at[1] - anchor[1];
            if dy.abs() > dx.abs() * ratio {
                corner[0] = anchor[0] + dy.abs() / ratio * sign(0);
            } else {
                corner[1] = anchor[1] + dx.abs() * ratio * sign(1);
            }
        }
        if item.json_node.is_some() {
            corner = corner.map(f64::round);
        }
        let fixed = if m.alt {
            // Mirroring the snapped corner also preserves the half-unit center
            // of an odd-sized integer JSON Canvas node.
            [
                anchor[0] + (anchor[0] - corner[0]),
                anchor[1] + (anchor[1] - corner[1]),
            ]
        } else {
            anchor
        };
        let raw = CanvasRect::between(fixed, corner);
        let mut fitted = doc.drawing().fit_label(item, raw)?;
        // A label can require more room. Grow away from the anchor, including
        // when dragging a top or left handle.
        if m.alt {
            fitted.x = anchor[0] - fitted.width * 0.5;
            fitted.y = anchor[1] - fitted.height * 0.5;
        } else {
            if before(0) {
                fitted.x = anchor[0] - fitted.width;
            }
            if before(1) {
                fitted.y = anchor[1] - fitted.height;
            }
        }
        Ok(fitted)
    }
}

use super::CanvasRect;
use facet::Facet;

/// A [JSON Canvas edge](https://jsoncanvas.org/spec/1.0/#edges) attachment side.
#[derive(Clone, Copy, Debug, Facet, Eq, PartialEq)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum JsonCanvasSide {
    Top,
    Right,
    Bottom,
    Left,
}

impl JsonCanvasSide {
    pub(super) fn at(self, rect: CanvasRect) -> [f64; 2] {
        let [x, y] = rect.center();
        match self {
            Self::Top => [x, rect.y],
            Self::Right => [rect.x + rect.width, y],
            Self::Bottom => [x, rect.y + rect.height],
            Self::Left => [rect.x, y],
        }
    }

    pub(super) fn facing(rect: CanvasRect, target: [f64; 2]) -> Self {
        let [x, y] = rect.center();
        let dx = (target[0] - x) / rect.width.max(1.);
        let dy = (target[1] - y) / rect.height.max(1.);
        if dx.abs() > dy.abs() {
            if dx < 0. { Self::Left } else { Self::Right }
        } else if dy < 0. {
            Self::Top
        } else {
            Self::Bottom
        }
    }
}

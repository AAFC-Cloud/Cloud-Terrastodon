use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// World-space bounds with nonnegative dimensions. Path endpoints can be
/// coincident on one axis, so a horizontal or vertical line is valid.
#[derive(Clone, Copy, Debug, Default, Facet, PartialEq)]
pub struct CanvasRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl CanvasRect {
    pub fn between([ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> Self {
        Self {
            x: ax.min(bx),
            y: ay.min(by),
            width: (ax - bx).abs(),
            height: (ay - by).abs(),
        }
    }

    pub fn validate(self) -> Result<()> {
        ensure!(
            self.x.is_finite()
                && self.y.is_finite()
                && self.width.is_finite()
                && self.height.is_finite()
                && self.width >= 0.0
                && self.height >= 0.0
                && (self.x + self.width).is_finite()
                && (self.y + self.height).is_finite(),
            "Invalid canvas bounds"
        );
        Ok(())
    }

    pub fn center(self) -> [f64; 2] {
        [self.x + self.width * 0.5, self.y + self.height * 0.5]
    }

    pub fn end(self) -> [f64; 2] {
        [self.x + self.width, self.y + self.height]
    }

    pub fn translated(self, [dx, dy]: [f64; 2]) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    pub fn expand(self, margin: f64) -> Self {
        Self {
            x: self.x - margin,
            y: self.y - margin,
            width: self.width + margin * 2.,
            height: self.height + margin * 2.,
        }
    }

    pub fn intersects(self, other: Self) -> bool {
        self.x <= other.x + other.width
            && self.x + self.width >= other.x
            && self.y <= other.y + other.height
            && self.y + self.height >= other.y
    }

    pub fn contains(self, [x, y]: [f64; 2]) -> bool {
        self.x <= x && self.y <= y && x <= self.x + self.width && y <= self.y + self.height
    }

    pub fn union(self, other: Self) -> Self {
        Self::between(
            [self.x.min(other.x), self.y.min(other.y)],
            [
                (self.x + self.width).max(other.x + other.width),
                (self.y + self.height).max(other.y + other.height),
            ],
        )
    }

    pub fn enclosing(points: &[[f64; 2]]) -> Option<Self> {
        points
            .iter()
            .map(|&p| Self::between(p, p))
            .reduce(Self::union)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasRect);

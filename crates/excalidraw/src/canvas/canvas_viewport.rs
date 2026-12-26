use super::CanvasCoordinate;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Last visible world rectangle, including the original window aspect ratio.
/// Size is in logical points, independent of monitor scale and preview size.
#[derive(Clone, Copy, Debug, Facet, PartialEq)]
pub struct CanvasViewport {
    pub center: [f64; 2],
    pub zoom: f64,
    pub size: [f64; 2],
}

impl Default for CanvasViewport {
    fn default() -> Self {
        Self {
            center: [0., 0.],
            zoom: 1.,
            size: [1080., 720.],
        }
    }
}

impl CanvasViewport {
    pub fn validate(self) -> Result<()> {
        ensure!(
            self.size.iter().all(|&v| v.is_finite() && v > 0.)
                && self.zoom.is_finite()
                && self.zoom > 0.,
            "Canvas size and zoom must be positive and finite"
        );
        self.bounds().validate()
    }

    /// Resolve partially specified paste coordinates before reading a source.
    pub fn insertion_point(
        self,
        x: Option<CanvasCoordinate>,
        y: Option<CanvasCoordinate>,
    ) -> Result<[f64; 2]> {
        self.validate()?;
        Ok([
            x.map_or(self.center[0], CanvasCoordinate::get),
            y.map_or(self.center[1], CanvasCoordinate::get),
        ])
    }

    pub(super) fn validate_point(point: [f64; 2]) -> Result<()> {
        for coordinate in point {
            CanvasCoordinate::try_from(coordinate)?;
        }
        Ok(())
    }

    pub fn bounds(self) -> CanvasRect {
        let width = self.size[0] / self.zoom;
        let height = self.size[1] / self.zoom;
        CanvasRect {
            x: self.center[0] - width * 0.5,
            y: self.center[1] - height * 0.5,
            width,
            height,
        }
    }

    pub fn world(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            self.center[0] + (x - self.size[0] * 0.5) / self.zoom,
            self.center[1] + (y - self.size[1] * 0.5) / self.zoom,
        ]
    }

    pub fn screen(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            (x - self.center[0]) * self.zoom + self.size[0] * 0.5,
            (y - self.center[1]) * self.zoom + self.size[1] * 0.5,
        ]
    }

    /// Zoom around a point in the editor so the same world point stays under it.
    pub fn zoom_at(&mut self, point: [f64; 2], factor: f64) {
        if !factor.is_finite() || factor <= 0. {
            return;
        }
        // Fit can produce extremely small scales. A fixed minimum would
        // reverse the next zoom-out and move previously visible content away.
        let mut next = *self;
        let before = self.world(point);
        next.zoom = (self.zoom * factor).min(self.zoom.max(64.));
        let after = next.world(point);
        next.center[0] += before[0] - after[0];
        next.center[1] += before[1] - after[1];
        if next.validate().is_ok() {
            *self = next;
        }
    }

    pub fn fit(&mut self, bounds: CanvasRect, allow_zoom_in: bool) {
        self.center = bounds.center();
        self.zoom = ((self.size[0] * 0.88 / bounds.width.max(1.))
            .min(self.size[1] * 0.88 / bounds.height.max(1.)))
        .min(if allow_zoom_in { 64. } else { 1. });
    }

    /// Keep context for an already visible result. Use the upstream
    /// [14 point legibility threshold](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/excalidraw/components/SearchMenu.tsx#L216)
    /// and the actual editor dimensions when bringing small text into view.
    pub(super) fn reveal(&mut self, element: &CanvasElement) -> Result<()> {
        let target = element.reveal_bounds();
        let view = self.bounds();
        // A non-text shape can have a default font size on the wire.
        // Preserve its surroundings when it is already fully visible.
        let font = element
            .card
            .as_ref()
            .and_then(|card| card.lines.first().map(|l| l.size))
            .or_else(|| {
                (element.kind == CanvasElementKind::Text || element.edge_caption.is_some())
                    .then_some(element.font_size)
            });
        let minimum = font
            .filter(|size| size.is_finite() && *size > 0.)
            .map_or(0., |size| (14. / size).min(64.));
        if view.contains([target.x, target.y])
            && view.contains(target.end())
            && self.zoom >= minimum
        {
            return Ok(());
        }
        let maximum = self.zoom.max(1.).max(minimum);
        self.fit(target, true);
        self.zoom = self.zoom.min(maximum);
        self.validate()
    }

    /// Fit the saved view, including its empty space, inside a thumbnail.
    pub fn preview(self, size: [f64; 2]) -> Self {
        let scale = (size[0] / self.size[0]).min(size[1] / self.size[1]);
        Self {
            center: self.center,
            zoom: self.zoom * scale,
            size: [self.size[0] * scale, self.size[1] * scale],
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasViewport);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_out_from_a_large_scene_remains_monotonic_and_finite() {
        let mut view = CanvasViewport::default();
        view.fit(
            CanvasRect {
                x: -5e8,
                y: -2e8,
                width: 1e9,
                height: 4e8,
            },
            false,
        );
        let pointer = [222., 400.];
        let world = view.world(pointer);
        let fitted = view.zoom;
        assert!(fitted < 0.0001);
        view.zoom_at(pointer, 0.8);
        assert!(view.zoom < fitted);
        for (actual, expected) in view.screen(world).into_iter().zip(pointer) {
            assert!((actual - expected).abs() < 1e-9);
        }
        let saved = view;
        for factor in [0., -0.1, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE] {
            view.zoom_at(pointer, factor);
            assert_eq!(view, saved);
        }
        // A custom view above the UI limit cannot invert the direction either.
        view.zoom = 100.;
        view.zoom_at(pointer, 1.1);
        assert_eq!(view.zoom, 100.);
        view.zoom_at(pointer, 0.9);
        assert_eq!(view.zoom, 90.);
    }

    #[test]
    fn zoom_keeps_cursor_fixed_and_preview_keeps_world_extent() {
        let mut view = CanvasViewport {
            center: [-80., 22.],
            zoom: 0.32,
            size: [1000., 800.],
        };
        let pointer = [812., 123.];
        let world = view.world(pointer);
        view.zoom_at(pointer, 2.);
        assert_eq!(view.screen(world), pointer);
        let preview = view.preview([180., 90.]);
        assert_eq!(preview.size, [112.5, 90.]);
        let expected = view.bounds();
        let actual = preview.bounds();
        assert_eq!(preview.center, view.center);
        assert!((actual.width - expected.width).abs() < 1e-9);
        assert!((actual.height - expected.height).abs() < 1e-9);
        assert!(CanvasViewport { zoom: 0., ..view }.validate().is_err());
    }
}

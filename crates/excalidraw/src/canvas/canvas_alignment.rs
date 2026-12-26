use super::CanvasDocument;
use super::CanvasDrawing;
use super::CanvasRect;
use super::CanvasScene;
use super::canvas_layout_unit::CanvasLayoutUnit;
use crate::ExcalidrawElementId;
use eyre::Result;
use facet::Facet;

/// Align independent shapes or groups to their common bounds, as in
/// [Excalidraw's alignElements](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/align.ts).
/// A horizontal center shares x, and a vertical center shares y.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
#[facet(rename_all = "snake_case")]
pub enum CanvasAlignment {
    Left,
    HorizontalCenter,
    Right,
    Top,
    VerticalCenter,
    Bottom,
}

impl CanvasDocument {
    pub fn can_align(&self) -> bool {
        self.selection.len() >= 2 && self.grouping().layout_units(self.drawing()).len() >= 2
    }
}

impl CanvasAlignment {
    fn delta(self, common: CanvasRect, unit: CanvasRect) -> [f64; 2] {
        match self {
            Self::Left => [common.x - unit.x, 0.],
            Self::HorizontalCenter => [common.center()[0] - unit.center()[0], 0.],
            Self::Right => [common.end()[0] - unit.end()[0], 0.],
            Self::Top => [0., common.y - unit.y],
            Self::VerticalCenter => [0., common.center()[1] - unit.center()[1]],
            Self::Bottom => [0., common.end()[1] - unit.end()[1]],
        }
    }

    pub(super) fn apply(
        self,
        scene: &mut CanvasScene,
        drawing: &CanvasDrawing,
        selection: &[ExcalidrawElementId],
    ) -> Result<()> {
        CanvasLayoutUnit::place(scene, drawing, selection, 2, |units, mut common| {
            // A native shape can reach a JSON node's snapped edge or
            // center exactly, even when the native shape is larger. Only
            // constrained units should choose a grid position. If there
            // are none, use the original union without rounding.
            let mut constrained = units.iter().filter(|unit| unit.grid_origin().is_some());
            let anchor = match self {
                Self::HorizontalCenter => {
                    constrained.max_by(|a, b| a.bounds.width.total_cmp(&b.bounds.width))
                }
                Self::VerticalCenter => {
                    constrained.max_by(|a, b| a.bounds.height.total_cmp(&b.bounds.height))
                }
                _ => constrained.next(),
            };
            if let Some(anchor) = anchor {
                // Two JSON nodes with odd and even widths cannot share
                // an exact center. Do not re-center the union if every
                // unit has already reached its nearest possible position.
                if units
                    .iter()
                    .all(|unit| unit.snap(self.delta(anchor.bounds, unit.bounds)) == [0., 0.])
                {
                    return;
                }
                common = anchor
                    .bounds
                    .translated(anchor.snap(self.delta(common, anchor.bounds)));
            }
            for unit in units {
                unit.delta = self.delta(common, unit.bounds);
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(CanvasAlignment);

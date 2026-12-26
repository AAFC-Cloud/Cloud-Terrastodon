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
            // The widest or tallest unit determines the new outer bounds.
            // Anchor the others to the center it can actually reach. This
            // makes a second press a no-op even for odd/even JSON nodes.
            if matches!(self, Self::HorizontalCenter | Self::VerticalCenter) {
                let size = |unit: &CanvasLayoutUnit<'_>| {
                    if self == Self::HorizontalCenter {
                        unit.bounds.width
                    } else {
                        unit.bounds.height
                    }
                };
                if let Some(anchor) = units.iter().max_by(|a, b| size(a).total_cmp(&size(b))) {
                    let desired = self.delta(common, anchor.bounds);
                    let actual = anchor.snap(desired);
                    common = common.translated([actual[0] - desired[0], actual[1] - desired[1]]);
                }
            }
            for unit in units {
                unit.delta = self.delta(common, unit.bounds);
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(CanvasAlignment);

use super::CanvasDocument;
use super::CanvasDrawing;
use super::CanvasRect;
use super::CanvasScene;
use super::canvas_layout_unit::CanvasLayoutUnit;
use crate::ExcalidrawElementId;
use eyre::Result;
use facet::Facet;

/// Evenly space shapes or groups, following
/// [distributeElements](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/distribute.ts).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
#[facet(rename_all = "snake_case")]
pub enum CanvasDistribution {
    Horizontal,
    Vertical,
}

impl CanvasDocument {
    pub fn can_distribute(&self) -> bool {
        self.selection.len() >= 3 && self.grouping().layout_units(self.drawing()).len() >= 3
    }
}

impl CanvasDistribution {
    pub(super) fn apply(
        self,
        scene: &mut CanvasScene,
        drawing: &CanvasDrawing,
        selection: &[ExcalidrawElementId],
    ) -> Result<()> {
        CanvasLayoutUnit::place(scene, drawing, selection, 3, |units, common| {
            self.space(units, common)
        })
    }

    fn space(self, units: &mut [CanvasLayoutUnit<'_>], common: CanvasRect) {
        let axis = usize::from(self == Self::Vertical);
        let start = |b: CanvasRect| [b.x, b.y][axis];
        let size = |b: CanvasRect| [b.width, b.height][axis];
        let center = |b: CanvasRect| b.center()[axis];
        // A stable sort keeps the layer order for ties. Only these transient
        // layout units are sorted. The scene itself keeps its paint order.
        units.sort_by(|a, b| center(a.bounds).total_cmp(&center(b.bounds)));
        let occupied = units.iter().map(|unit| size(unit.bounds)).sum::<f64>();
        let last = units.len() - 1;
        let gap = (size(common) - occupied) / last as f64;
        if gap < 0. {
            // A negative gap would hide smaller items. Preserve the two
            // outermost centers even if one wide shape encloses both ends.
            let first = center(units[0].bounds);
            let step = (center(units[last].bounds) - first) / last as f64;
            for (i, unit) in units[1..last].iter_mut().enumerate() {
                unit.delta[axis] = first + (i + 1) as f64 * step - center(unit.bounds);
            }
        } else {
            let mut edge = start(common);
            for (i, unit) in units.iter_mut().enumerate() {
                let next = if i == last {
                    common.end()[axis] - size(unit.bounds)
                } else {
                    edge + i as f64 * gap
                };
                unit.delta[axis] = next - start(unit.bounds);
                edge += size(unit.bounds);
            }
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasDistribution);

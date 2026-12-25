use super::CanvasDocument;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasGroupSelection;
use super::CanvasRect;
use super::CanvasScene;
use super::canvas_document::translate;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::edit;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashMap;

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
        self.selection.len() >= 2 && self.grouping().alignment_units(self.drawing()).len() >= 2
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
        let chosen = CanvasGroupSelection::read(drawing, selection);
        let groups = chosen.alignment_units(drawing);
        ensure!(
            groups.len() >= 2,
            "Select two or more independent elements or complete unlocked groups. Connected arrows follow their targets."
        );
        let mut units = Vec::with_capacity(groups.len());
        for members in groups {
            if let Some(bounds) = members
                .iter()
                .map(|item| item.alignment_bounds())
                .reduce(CanvasRect::union)
            {
                units.push((members, bounds));
            }
        }
        let Some(common) = units
            .iter()
            .map(|(_, bounds)| *bounds)
            .reduce(CanvasRect::union)
        else {
            return Ok(());
        };
        common.validate()?;
        let mut shifts = HashMap::new();
        for (members, bounds) in units {
            let mut delta = self.delta(common, bounds);
            if let Some(node) = members.iter().find(|item| item.json_node.is_some()) {
                // JSON Canvas positions are integral. Round the destination
                // once for the entire group so a half-pixel tie is stable.
                for (offset, origin) in delta.iter_mut().zip([node.bounds.x, node.bounds.y]) {
                    if *offset != 0. {
                        *offset = (origin + *offset).round() - origin;
                    }
                }
            }
            if delta != [0., 0.] {
                for item in members {
                    if item.label.is_none() {
                        shifts.insert(&item.id, delta);
                    }
                }
            }
        }
        if shifts.is_empty() {
            return Ok(());
        }

        // All deltas refer to the original scene. Edit each element at
        // most once, then let the normal label and JSON edge passes run.
        for (fields, item) in scene
            .elements
            .iter_mut()
            .filter(|fields| !deleted(fields))
            .zip(&drawing.elements)
        {
            if let Some(&delta) = shifts.get(&item.id) {
                edit(fields, |fields| translate(fields, delta))?;
            } else if !item.json_edge && item.bindings.iter().any(Option::is_some) {
                item.move_connections(fields, drawing, chosen.contains(&item.id), |id| {
                    shifts.get(id).copied()
                })?;
            }
        }
        Ok(())
    }
}

impl CanvasElement {
    /// Stroke widths, selection handles and decorations are not alignment
    /// anchors. Use the shape's geometry in world coordinates.
    fn alignment_bounds(&self) -> CanvasRect {
        let rect = self.route_bounds();
        if self.angle == 0. {
            return rect;
        }
        let (sin, cos) = self.angle.sin_cos();
        let extent = |a: f64, b: f64| match self.kind {
            CanvasElementKind::Ellipse => a.hypot(b),
            CanvasElementKind::Diamond => a.abs().max(b.abs()),
            _ => a.abs() + b.abs(),
        };
        let width = extent(rect.width * cos, rect.height * sin);
        let height = extent(rect.width * sin, rect.height * cos);
        let [cx, cy] = self.rotate(rect.center(), false);
        CanvasRect {
            x: cx - width / 2.,
            y: cy - height / 2.,
            width,
            height,
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasAlignment);

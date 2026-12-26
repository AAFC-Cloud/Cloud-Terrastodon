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
use std::collections::HashMap;

/// A group or single shape moves as a unit during alignment and spacing.
/// Labels affect its footprint but follow the shape in the label pass.
pub(super) struct CanvasLayoutUnit<'a> {
    members: Vec<&'a CanvasElement>,
    pub bounds: CanvasRect,
    pub delta: [f64; 2],
}

impl CanvasLayoutUnit<'_> {
    pub(super) fn grid_origin(&self) -> Option<[f64; 2]> {
        self.members
            .iter()
            .find(|item| item.json_node.is_some())
            .map(|item| [item.bounds.x, item.bounds.y])
    }

    pub(super) fn snap(&self, mut delta: [f64; 2]) -> [f64; 2] {
        // JSON Canvas positions are integral. Round the destination once for
        // the entire group, including its labels and attached connectors.
        if let Some(origin) = self.grid_origin() {
            for (offset, origin) in delta.iter_mut().zip(origin) {
                if *offset != 0. {
                    *offset = (origin + *offset).round() - origin;
                }
            }
        }
        // Recomputing an already aligned edge or gap can leave a tiny
        // residue. Do not create another revision for a change below one
        // billionth of a world unit. Explicit move actions remain exact.
        delta.map(|offset| if offset.abs() < 1e-9 { 0. } else { offset })
    }

    pub fn place(
        scene: &mut CanvasScene,
        drawing: &CanvasDrawing,
        selection: &[ExcalidrawElementId],
        minimum: usize,
        arrange: impl FnOnce(&mut [CanvasLayoutUnit<'_>], CanvasRect),
    ) -> Result<()> {
        let chosen = CanvasGroupSelection::read(drawing, selection);
        let groups = chosen.layout_units(drawing);
        ensure!(
            groups.len() >= minimum,
            "Select {minimum} or more independent elements or complete unlocked groups. Connected arrows follow their targets."
        );
        let mut units = Vec::with_capacity(groups.len());
        for members in groups {
            if let Some(bounds) = members
                .iter()
                .map(|item| item.layout_bounds())
                .reduce(CanvasRect::union)
            {
                units.push(CanvasLayoutUnit {
                    members,
                    bounds,
                    delta: [0.; 2],
                });
            }
        }
        let Some(common) = units.iter().map(|u| u.bounds).reduce(CanvasRect::union) else {
            return Ok(());
        };
        common.validate()?;
        arrange(&mut units, common);
        let mut shifts = HashMap::new();
        for unit in units {
            let delta = unit.snap(unit.delta);
            if delta != [0., 0.] {
                for item in unit.members {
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
    fn layout_bounds(&self) -> CanvasRect {
        if self.kind.is_path() && (self.angle != 0. || self.rounded || self.elbowed) {
            // Culling uses conservative control bounds. For alignment use
            // the same world-space polyline as the painter and hit tester.
            return self
                .path()
                .iter()
                .map(|&p| {
                    let at = self.rotate(p, false);
                    CanvasRect::between(at, at)
                })
                .reduce(CanvasRect::union)
                .unwrap_or(self.bounds);
        }
        let rect = self.bounds;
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

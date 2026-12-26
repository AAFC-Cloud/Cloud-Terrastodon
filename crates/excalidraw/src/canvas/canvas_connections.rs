//! Maintain the reciprocals of changed arrow and text bindings. Leave
//! unrelated entries and their opaque fields intact.
use super::CanvasAction;
use super::CanvasBinding;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasScene;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_document::path_geometry;
use super::canvas_document::translate;
use super::canvas_record::CanvasRecord;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;

const FIXED_ROUTE_MESSAGE: &str = "Cannot reshape a fixed or rotated route. Move the arrow and both targets together, or move the arrow separately to detach it.";

impl CanvasElement {
    /// A constrained route can travel with both attached targets. Its
    /// vertices and fixed segment positions are local to the first point.
    pub fn carries_route(&self, moves: impl Fn(&ExcalidrawElementId) -> bool) -> bool {
        (self.fixed_route || self.angle != 0.)
            && self
                .bindings
                .iter()
                .all(|b| b.as_ref().is_some_and(|b| moves(&b.element_id)))
    }

    pub(super) fn adjust_connections(
        &self,
        fields: &mut CanvasRecord,
        drawing: &CanvasDrawing,
        action: &CanvasAction,
        selected: &HashSet<&str>,
    ) -> Result<()> {
        if self.bindings.iter().all(Option::is_none) {
            return Ok(());
        }
        match action {
            CanvasAction::Delete
                if self
                    .bindings
                    .iter()
                    .flatten()
                    .any(|b| selected.contains(b.element_id.0.as_str())) =>
            {
                fields.edit(|fields| self.detach(fields, |id| selected.contains(id)))?;
            }
            CanvasAction::Move { delta } => {
                self.move_connections(fields, drawing, false, |target| {
                    selected.contains(target.0.as_str()).then_some(*delta)
                })?;
            }
            CanvasAction::Resize { .. } | CanvasAction::FlipImage { .. } => {
                if !self
                    .bindings
                    .iter()
                    .flatten()
                    .any(|b| selected.contains(b.element_id.0.as_str()))
                {
                    return Ok(());
                }
                let frame = |target: &CanvasElement| {
                    if !selected.contains(target.id.0.as_str()) {
                        return None;
                    }
                    match action {
                        CanvasAction::Resize { bounds } if *bounds != target.bounds => {
                            Some((*bounds, target.angle))
                        }
                        // The JSON Canvas route follows the node's side,
                        // independent of its image orientation.
                        CanvasAction::FlipImage { .. } if !self.json_edge && target.angle != 0. => {
                            Some((target.bounds, -target.angle))
                        }
                        _ => None,
                    }
                };
                if self.fixed_route || self.angle != 0. {
                    let moved = self.bindings.iter().flatten().any(|binding| {
                        drawing
                            .element(&binding.element_id)
                            .and_then(frame)
                            .is_some()
                    });
                    ensure!(!moved, "{FIXED_ROUTE_MESSAGE}");
                } else if let Some(arrow) = drawing.follow_frames(self, frame) {
                    fields.edit(|fields| path_geometry(fields, &arrow.points))?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Each end may travel a different distance when aligning its owners.
    /// Only a common displacement can carry a fixed route intact.
    pub(super) fn move_connections(
        &self,
        fields: &mut CanvasRecord,
        drawing: &CanvasDrawing,
        carry_bends: bool,
        movement: impl Fn(&ExcalidrawElementId) -> Option<[f64; 2]>,
    ) -> Result<()> {
        let [start, end] = self.bindings.each_ref().map(|binding| {
            binding
                .as_ref()
                .and_then(|b| movement(&b.element_id))
                .unwrap_or([0., 0.])
        });
        if start == [0., 0.] && end == [0., 0.] {
            return Ok(());
        }
        let rigid = self.fixed_route || self.angle != 0.;
        if start == end && (rigid || carry_bends) {
            fields.edit(|fields| translate(fields, start))?;
            return Ok(());
        }
        ensure!(!rigid, "{FIXED_ROUTE_MESSAGE}");
        if let Some(arrow) = drawing.follow_targets(self, |target, bounds| {
            movement(target).map(|delta| bounds.translated(delta))
        }) {
            fields.edit(|fields| path_geometry(fields, &arrow.points))?;
        }
        Ok(())
    }

    pub(super) fn detach(
        &self,
        fields: &mut SceneFields,
        remove: impl Fn(&str) -> bool,
    ) -> Result<()> {
        for (key, binding) in BINDING_KEYS.into_iter().zip(&self.bindings) {
            if binding.as_ref().is_some_and(|b| remove(&b.element_id.0)) {
                set(fields, key, &Option::<CanvasBinding>::None)?;
            }
        }
        Ok(())
    }
}

fn pairs(drawing: &CanvasDrawing) -> BTreeSet<(&str, &str, &'static str)> {
    drawing
        .elements
        .iter()
        .flat_map(|item| {
            item.bindings
                .iter()
                .flatten()
                .map(|binding| (binding.element_id.0.as_str(), item.id.0.as_str(), "arrow"))
                .chain(
                    item.label
                        .iter()
                        .map(|label| (label.container_id.0.as_str(), item.id.0.as_str(), "text")),
                )
        })
        .collect()
}

pub(super) fn reconcile(
    before: &CanvasDrawing,
    after: &CanvasDrawing,
    scene: &mut CanvasScene,
) -> Result<()> {
    let prior = pairs(before);
    let current = pairs(after);
    if prior == current {
        return Ok(());
    }
    let mut changes = BTreeMap::new();
    for &(target, id, kind) in prior.symmetric_difference(&current) {
        changes
            .entry(target)
            .or_insert_with(BTreeMap::new)
            .insert(id, (kind, current.contains(&(target, id, kind))));
    }
    // The just-built projection has exactly one element per live row.
    // Use its validated ID and stop as soon as all changes are applied.
    for (fields, item) in scene
        .elements
        .iter_mut()
        .filter(|f| !deleted(f))
        .zip(&after.elements)
    {
        let Some(mut updates) = changes.remove(item.id.0.as_str()) else {
            continue;
        };
        let mut refs: Vec<SceneFields> = non_null(fields, "boundElements")
            .map(facet_json::from_str)
            .transpose()?
            .unwrap_or_default();
        refs.retain(|entry| {
            if let Some(id) = string(entry, "id")
                && let Some(&(kind, keep)) = updates.get(id.as_str())
                && string(entry, "type").as_deref() == Some(kind)
            {
                if keep {
                    updates.remove(id.as_str());
                }
                return keep;
            }
            true
        });
        for (id, (kind, add)) in updates {
            if add {
                let mut entry = SceneFields::new();
                set(&mut entry, "id", &id)?;
                set(&mut entry, "type", &kind)?;
                refs.push(entry);
            }
        }
        fields.edit(|fields| set(fields, "boundElements", &refs))?;
        if changes.is_empty() {
            break;
        }
    }
    Ok(())
}

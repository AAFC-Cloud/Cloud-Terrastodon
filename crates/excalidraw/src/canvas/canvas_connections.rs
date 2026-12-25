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
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::edit;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;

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
        fields: &mut SceneFields,
        drawing: &CanvasDrawing,
        action: &CanvasAction,
        selected: &HashSet<&str>,
    ) -> Result<()> {
        if self.bindings.iter().all(Option::is_none) {
            return Ok(());
        }
        match action {
            CanvasAction::Delete => {
                edit(fields, |fields| {
                    self.detach(fields, |id| selected.contains(id))
                })?;
            }
            CanvasAction::Move { .. } | CanvasAction::Resize { .. } => {
                if self.fixed_route || self.angle != 0. {
                    let moving = |target: &ExcalidrawElementId| {
                        selected.contains(target.0.as_str())
                            && match action {
                                CanvasAction::Move { delta } => *delta != [0., 0.],
                                CanvasAction::Resize { bounds } => {
                                    drawing.element(target).is_some_and(|b| b.bounds != *bounds)
                                }
                                _ => false,
                            }
                    };
                    if let CanvasAction::Move { delta } = action
                        && self.carries_route(moving)
                    {
                        edit(fields, |fields| translate(fields, *delta))?;
                        return Ok(());
                    }
                    ensure!(
                        !self
                            .bindings
                            .iter()
                            .flatten()
                            .any(|b| moving(&b.element_id)),
                        "Cannot reshape a fixed or rotated route. Move the arrow and both targets together, or move the arrow separately to detach it."
                    );
                    return Ok(());
                }
                if let Some(arrow) = drawing.follow_targets(self, |target, b| {
                    if !selected.contains(target.0.as_str()) {
                        return None;
                    }
                    match action {
                        CanvasAction::Move { delta } => Some(b.translated(*delta)),
                        CanvasAction::Resize { bounds } => Some(*bounds),
                        _ => None,
                    }
                }) {
                    edit(fields, |fields| path_geometry(fields, &arrow.points))?;
                }
            }
            _ => {}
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
    let before = pairs(before);
    let after = pairs(after);
    if before == after {
        return Ok(());
    }
    let mut changes = BTreeMap::new();
    for &(target, id, kind) in before.symmetric_difference(&after) {
        changes
            .entry(target)
            .or_insert_with(BTreeMap::new)
            .insert(id, (kind, after.contains(&(target, id, kind))));
    }
    for fields in scene.elements.iter_mut().filter(|f| !deleted(f)) {
        let Some(id) = string(fields, "id") else {
            continue;
        };
        let Some(mut updates) = changes.remove(id.as_str()) else {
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
        edit(fields, |fields| set(fields, "boundElements", &refs))?;
    }
    Ok(())
}

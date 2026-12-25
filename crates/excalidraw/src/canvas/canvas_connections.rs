//! Maintain the reciprocals of changed arrow and text bindings. Leave
//! unrelated entries and their opaque fields intact.
use super::CanvasAction;
use super::CanvasBinding;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasScene;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_document::path_geometry;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::edit;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;

impl CanvasElement {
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

    pub(super) fn copy_bindings(
        &self,
        fields: &mut SceneFields,
        copies: &HashMap<&str, ExcalidrawElementId>,
    ) -> Result<()> {
        for (key, binding) in BINDING_KEYS.into_iter().zip(&self.bindings) {
            if let Some(binding) = binding {
                if let Some(id) = copies.get(binding.element_id.0.as_str()) {
                    let mut binding = binding.clone();
                    binding.element_id = id.clone();
                    binding.write(fields, key)?;
                } else {
                    fields.remove(key);
                }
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
        let mut refs: Vec<SceneFields> = fields
            .get("boundElements")
            .filter(|v| v.as_str() != "null")
            .map(|v| facet_json::from_str(v.as_str()))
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

use super::CanvasDocument;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasGroupId;
use super::CanvasScene;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::edit;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use eyre::Result;
use eyre::ensure;
use std::collections::HashMap;
use std::collections::HashSet;

/// The outermost groups and independent items in an editor selection.
/// Bound labels travel with their owner and never count as another item.
pub struct CanvasGroupSelection<'a> {
    members: HashSet<&'a ExcalidrawElementId>,
    groups: HashSet<&'a CanvasGroupId>,
    singles: usize,
    complete: bool,
}

impl CanvasDocument {
    pub fn grouping(&self) -> CanvasGroupSelection<'_> {
        CanvasGroupSelection::read(self.drawing(), &self.selection)
    }
}

impl<'a> CanvasGroupSelection<'a> {
    pub(super) fn read(drawing: &'a CanvasDrawing, ids: &'a [ExcalidrawElementId]) -> Self {
        let members: HashSet<_> = ids.iter().collect();
        let mut groups = HashSet::new();
        let mut singles = 0;
        let mut complete = true;
        for element in &drawing.elements {
            if !members.contains(element.selection_id()) {
                continue;
            }
            complete &= !element.locked;
            if element.label.is_some() {
                continue;
            }
            if let Some(group) = element.group_ids.last() {
                groups.insert(group);
            } else {
                singles += 1;
            }
        }
        if !groups.is_empty() {
            complete &= drawing.elements.iter().all(|item| {
                members.contains(item.selection_id())
                    || !item
                        .group_ids
                        .last()
                        .is_some_and(|group| groups.contains(group))
            });
        }
        Self {
            members,
            groups,
            singles,
            complete,
        }
    }

    pub(super) fn contains(&self, id: &ExcalidrawElementId) -> bool {
        self.members.contains(id)
    }

    /// A single selected group exposes its children for layout. In a
    /// larger selection each outer group moves as one. See upstream
    /// [getSelectedElementsByGroup](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/groups.ts).
    pub(super) fn layout_units(&self, drawing: &'a CanvasDrawing) -> Vec<Vec<&'a CanvasElement>> {
        if !self.complete || self.members.len() < 2 {
            return Vec::new();
        }
        // Only independent geometry determines how many groups are in
        // this layout. An extra connector selected by Select all must not
        // hide the children of a single group.
        let selected = drawing
            .elements
            .iter()
            .filter(|e| self.contains(&e.id) && e.label.is_none() && !e.json_edge);
        let independent = selected
            .clone()
            .filter(|e| e.bindings.iter().all(Option::is_none));
        let mut groups = independent.clone().map(|e| e.group_ids.last());
        let inner = groups
            .next()
            .flatten()
            .is_some_and(|first| groups.all(|group| group == Some(first)));
        let group_at_level =
            |e: &'a CanvasElement| e.group_ids.iter().rev().nth(usize::from(inner));
        let labels = drawing
            .elements
            .iter()
            .filter_map(|item| item.label.as_ref().map(|label| (&label.container_id, item)))
            .collect::<HashMap<_, _>>();
        let mut units: Vec<Vec<&CanvasElement>> = Vec::new();
        let mut slots = HashMap::new();
        let mut owners = HashMap::new();
        for item in independent {
            let slot = match group_at_level(item) {
                Some(id) => *slots.entry(id).or_insert(units.len()),
                None => units.len(),
            };
            if slot == units.len() {
                units.push(Vec::new());
            }
            owners.insert(&item.id, slot);
            units[slot].push(item);
            if let Some(&label) = labels.get(&item.id) {
                units[slot].push(label);
            }
        }
        // A selected connector whose anchors all travel with one unit
        // contributes its bends and free tip to the footprint. Between
        // separate units, update just its attached tips after placement.
        for arrow in selected {
            let mut bindings = arrow.bindings.iter().flatten();
            let Some(&slot) = bindings.next().and_then(|b| owners.get(&b.element_id)) else {
                continue;
            };
            if bindings.any(|b| owners.get(&b.element_id) != Some(&slot))
                || group_at_level(arrow).is_some_and(|g| slots.get(g) != Some(&slot))
            {
                continue;
            }
            units[slot].push(arrow);
            if let Some(&label) = labels.get(&arrow.id) {
                units[slot].push(label);
            }
        }
        units
    }

    pub fn can_group(&self) -> bool {
        self.complete && self.groups.len() + self.singles >= 2
    }

    pub fn can_ungroup(&self) -> bool {
        self.complete && !self.groups.is_empty()
    }

    /// [Group and ungroup](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/excalidraw/actions/actionGroup.tsx)
    /// modify one nesting level. Preserve the stacking order within the
    /// group and collect its members at the highest selected position.
    pub(super) fn apply(
        &self,
        scene: &mut CanvasScene,
        drawing: &CanvasDrawing,
        outer: Option<CanvasGroupId>,
    ) -> Result<()> {
        ensure!(self.complete, "Select each complete, unlocked group first");
        if outer.is_some() {
            ensure!(
                self.can_group(),
                "Select at least two independent elements or groups"
            );
        } else {
            ensure!(self.can_ungroup(), "Select a complete group to ungroup");
        }
        let mut positions = Vec::new();
        let mut frame = None;
        for ((index, fields), item) in scene
            .elements
            .iter()
            .enumerate()
            .filter(|(_, f)| !deleted(f))
            .zip(&drawing.elements)
        {
            if !self.members.contains(item.selection_id()) {
                continue;
            }
            if outer.is_some() {
                let parent = non_null(fields, "frameId");
                ensure!(
                    *frame.get_or_insert(parent) == parent,
                    "Use Excalidraw to group across frames"
                );
            } else if !item
                .group_ids
                .last()
                .is_some_and(|g| self.groups.contains(g))
            {
                continue;
            }
            positions.push((index, item));
        }
        let Some(&(last, _)) = positions.last() else {
            eyre::bail!("No group members are available");
        };
        let reordered = outer.is_some() && positions[0].0 + positions.len() != last + 1;
        for &(index, item) in &positions {
            let fields = &mut scene.elements[index];
            let mut groups = item.group_ids.clone();
            if let Some(id) = &outer {
                groups.push(id.clone());
            } else {
                groups.pop();
            }
            edit(fields, |fields| {
                if reordered {
                    // Upstream derives missing fractional indices from the array.
                    fields.remove("index");
                }
                set(fields, "groupIds", &groups)
            })?;
        }
        if reordered {
            let mut i = 0;
            let mut selected = positions.into_iter().map(|(index, _)| index).peekable();
            let moved = scene
                .elements
                .extract_if(..=last, |_| {
                    let member = selected.next_if_eq(&i).is_some();
                    i += 1;
                    member
                })
                .collect::<Vec<_>>();
            let slot = last + 1 - moved.len();
            scene.elements.splice(slot..slot, moved);
        }
        Ok(())
    }
}

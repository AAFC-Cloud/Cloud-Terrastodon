use super::CanvasDrawing;
use super::CanvasScene;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::edit;
use crate::interactive_scene_fields::non_null;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashMap;
use std::collections::HashSet;

/// Change paint order without changing geometry or the selection. See
/// [Excalidraw's layer actions](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/excalidraw/actions/actionZindex.tsx).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum CanvasLayerMove {
    Backward,
    Forward,
    Back,
    Front,
}

impl CanvasLayerMove {
    pub(super) fn apply(
        self,
        scene: &mut CanvasScene,
        drawing: &CanvasDrawing,
        selection: &[ExcalidrawElementId],
    ) -> Result<()> {
        ensure!(!selection.is_empty(), "Select at least one element first");
        let selected = selection.iter().collect::<HashSet<_>>();
        let len = scene.elements.len();
        // Work toward the front. Reversing the walk and its result gives
        // the opposite move with identical rules at either end.
        let reverse = matches!(self, Self::Back | Self::Backward);
        let source = |i: usize| if reverse { len - i - 1 } else { i };
        let mut moving = vec![None; len];
        let mut through = (0..len).collect::<Vec<_>>();
        let mut first = HashMap::new();
        for ((raw, fields), item) in scene
            .elements
            .iter()
            .enumerate()
            .filter(|(_, f)| !deleted(f))
            .zip(&drawing.elements)
        {
            let i = source(raw);
            let chosen = selected.contains(item.selection_id());
            ensure!(
                !chosen || !item.locked,
                "Cannot move a locked element or label"
            );
            moving[i] = Some(chosen);

            // A step crosses a whole container, outer group or frame,
            // even if a legacy file places another record inside it.
            let mut link = |kind: &'static str, id: String| -> Result<()> {
                let j = *first.entry((kind, id)).or_insert(i);
                ensure!(
                    moving[j] == moving[i],
                    "Select the entire group to change layer order. Use Excalidraw for edits inside a frame."
                );
                let start = i.min(j);
                through[start] = through[start].max(i.max(j));
                Ok(())
            };
            link("element", item.selection_id().0.clone())?;
            if let Some(raw) = non_null(fields, "frameId") {
                link(
                    "element",
                    facet_json::from_str(raw).wrap_err("Invalid frame ID")?,
                )?;
            }
            if let Some(raw) = non_null(fields, "groupIds")
                && let Some(outer) = facet_json::from_str::<Vec<String>>(raw)
                    .wrap_err("Invalid group IDs")?
                    .pop()
            {
                link("group", outer)?;
            }
        }
        let order = self.order(&moving, &through);
        if order.iter().copied().eq(0..len) {
            return Ok(());
        }
        let mut reordered = Vec::with_capacity(len);
        for (slot, i) in order.into_iter().enumerate() {
            let row = &mut scene.elements[source(i)];
            if slot != i && moving[i] == Some(true) && row.contains_key("index") {
                // Upstream restore synchronizes missing fractional indices
                // from array order. Leave every stationary key intact.
                edit(row, |fields| {
                    fields.remove("index");
                    Ok(())
                })?;
            }
            reordered.push(std::mem::take(row));
        }
        if reverse {
            reordered.reverse();
        }
        scene.elements = reordered;
        Ok(())
    }

    fn order(self, moving: &[Option<bool>], through: &[usize]) -> Vec<usize> {
        let mut result = Vec::with_capacity(moving.len());
        let mut pending = Vec::new();
        // A deleted record neither consumes a step nor changes the order
        // of an already frontmost selection.
        let limit = moving
            .iter()
            .rposition(|v| *v == Some(false))
            .map_or(0, |i| i + 1);
        let mut end = match self {
            Self::Front | Self::Back => limit,
            Self::Forward | Self::Backward => 0,
        };
        let mut crossed = false;
        for i in 0..limit {
            end = end.max(through[i]);
            if moving[i] == Some(true) {
                pending.push(i);
            } else {
                result.push(i);
                crossed |= moving[i].is_some() && !pending.is_empty();
            }
            if crossed && i == end {
                result.append(&mut pending);
                crossed = false;
            }
        }
        result.append(&mut pending);
        result.extend(limit..moving.len());
        result
    }
}

cloud_terrastodon_registry::register_thing!(CanvasLayerMove);

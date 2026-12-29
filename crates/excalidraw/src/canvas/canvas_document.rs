use super::CanvasAction;
use super::CanvasAsset;
use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasCard;
use super::CanvasClipboard;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasGroupId;
use super::CanvasGroupSelection;
use super::CanvasImageCrop;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::CanvasRect;
use super::CanvasResourceAddress;
use super::CanvasScene;
use super::CanvasTypeface;
use super::CanvasViewport;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_connections::reconcile;
use super::canvas_element_cache::CanvasElementCache;
use super::canvas_record::coordinate;
use super::canvas_scene_encoding::CanvasSceneEncoding;
use super::canvas_text_layout::CanvasTextLayout;
use crate::ExcalidrawArrowhead;
use crate::ExcalidrawElementBase;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::custom_data;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use crate::interactive_scene_fields::token;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::TryLockError;
use uuid::Uuid;

#[cfg(test)]
#[path = "canvas_document_encoding_tests.rs"]
mod encoding_tests;

/// A point-in-time editor session. Document geometry and opaque fields stay in
/// sync through a single mutation boundary. View changes share both payloads.
#[derive(Clone, Debug)]
pub struct CanvasDocument {
    scene: Arc<CanvasScene>,
    drawing: Arc<CanvasDrawing>,
    // Shared by edits descended from this open document. Only a save
    // worker accesses the encoding. The UI shares the handle on clone.
    encoding: Arc<Mutex<CanvasSceneEncoding>>,
    pub viewport: CanvasViewport,
    pub selection: Vec<ExcalidrawElementId>,
}

impl CanvasDocument {
    pub fn open(scene: CanvasScene) -> Result<Self> {
        let drawing = CanvasDrawing::read(&scene)?;
        let mut viewport = CanvasViewport::default();
        if let Some(bounds) = drawing.bounds() {
            viewport.fit(bounds, false);
        }
        Ok(Self {
            scene: Arc::new(scene),
            drawing: Arc::new(drawing),
            encoding: Arc::default(),
            viewport,
            selection: Vec::new(),
        })
    }

    pub fn scene(&self) -> &CanvasScene {
        &self.scene
    }

    /// A new drawing may share immutable records with another drawing,
    /// but its own saves must never displace or retain the other history.
    pub(super) fn start_history(&mut self) {
        self.selection.clear();
        self.encoding = Arc::default();
    }

    pub(super) fn revision_json(&self) -> Result<String> {
        let mut encoding = match self.encoding.try_lock() {
            Ok(encoding) => encoding,
            // Concurrent snapshots can always use the canonical serializer.
            Err(TryLockError::WouldBlock) => return Ok(facet_json::to_string(self.scene())?),
            Err(TryLockError::Poisoned(error)) => {
                tracing::warn!(
                    "Rebuilding the canvas revision cache after an interrupted encoding"
                );
                let mut encoding = error.into_inner();
                *encoding = CanvasSceneEncoding::default();
                self.encoding.clear_poison();
                encoding
            }
        };
        encoding.encode(&self.scene)
    }

    pub fn drawing(&self) -> &CanvasDrawing {
        &self.drawing
    }

    pub fn same_content(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.scene, &other.scene) || self.scene == other.scene
    }

    pub fn selected(&self) -> Option<&CanvasElement> {
        let [id] = self.selection.as_slice() else {
            return None;
        };
        self.drawing.element(id)
    }

    /// Editable text and bound labels, paired with their selected owners.
    pub fn selected_text(&self) -> impl Iterator<Item = (&CanvasElement, &CanvasElement)> {
        self.selection.iter().filter_map(|id| {
            let owner = self.drawing.element(id).filter(|e| !e.locked)?;
            let text = if owner.can_label() {
                self.drawing.label_for(id).filter(|e| !e.locked)?
            } else if owner.kind == CanvasElementKind::Text
                && owner.can_edit_text()
                && owner.json_node.is_none()
            {
                owner
            } else {
                return None;
            };
            Some((owner, text))
        })
    }

    /// The selection accepted by both reflection commands.
    pub fn selected_image(&self) -> Option<&CanvasElement> {
        self.selected()
            .filter(|item| item.kind == CanvasElementKind::Image && !item.locked)
    }

    /// Only a managed raster with a visible area can supply crop pixels.
    /// This is a metadata check. The editor loads only visible textures.
    pub fn crop_target(&self) -> Option<(&CanvasElement, &CanvasAsset)> {
        let item = self.selected_image()?;
        let asset = self.scene.asset(item.file_id.as_deref()?)?;
        (item.bounds.width > 0.
            && item.bounds.height > 0.
            && !asset.is_svg()
            && asset.digest().is_some())
        .then_some((item, asset))
    }

    /// A branch starts from one editable shape. When selecting just one
    /// member of a group, new children are independent of that group.
    pub fn branch_source(&self) -> Option<&CanvasElement> {
        self.selected().filter(|item| {
            item.kind.is_shape()
                && !item.locked
                && item.angle == 0.
                && item.json_node.is_none()
                && item.bounds.width > 0.
                && item.bounds.height > 0.
        })
    }

    /// Reopening and undo/redo keep the editable subset of the current
    /// selection. An insertion may have been undone or a previously
    /// independent label may now belong to a shape.
    pub(super) fn restore_selection(&mut self, requested: &[ExcalidrawElementId]) {
        if requested.is_empty() {
            self.selection.clear();
            return;
        }
        let editable = self
            .drawing()
            .elements
            .iter()
            .filter(|item| !item.locked)
            .map(|item| (&item.id, item.selection_id()))
            .collect::<HashMap<_, _>>();
        let mut seen = HashSet::new();
        self.selection = requested
            .iter()
            .filter_map(|id| {
                let &owner = editable.get(id)?;
                (editable.contains_key(owner) && seen.insert(owner)).then(|| owner.clone())
            })
            .collect();
    }

    /// Return a complete new state or leave the old one untouched on failure.
    pub fn apply(&self, actions: &[CanvasAction]) -> Result<Self> {
        self.apply_with_image_sizes(actions, |_| {
            Err(eyre!("Cropping requires original image dimensions"))
        })
    }

    /// Crop actions alone need the natural size. A desktop drag can use the
    /// dimensions already loaded with its texture. File-backed commands use
    /// the verified asset header, once per distinct source in the batch.
    pub fn apply_with_image_sizes(
        &self,
        actions: &[CanvasAction],
        mut size: impl FnMut(&CanvasAsset) -> Result<[u32; 2]>,
    ) -> Result<Self> {
        // Compare each action with the projection it starts from. For
        // instance, grouping a sheet and then annotating it should only
        // decode that new group once. Check locks for the whole batch.
        let mut current = Cow::Borrowed(self);
        for action in actions {
            let mut next = current.as_ref().clone();
            next.apply_one(action, &current, &mut size)?;
            current = Cow::Owned(next);
        }
        let next = current.into_owned();
        if !Arc::ptr_eq(&self.scene, &next.scene) && self.drawing.elements.iter().any(|e| e.locked)
        {
            self.check_locked(&next)?;
        }
        Ok(next)
    }

    /// Selecting only unlocked shapes is insufficient. Moving a target can
    /// reroute an arrow, and detaching a tip can rewrite its owner's list of
    /// bindings. Check the entire transaction, including both directions of
    /// those links, JSON Canvas edges, and records locked on import.
    fn check_locked(&self, next: &Self) -> Result<()> {
        let mut protected = self
            .drawing
            .elements
            .iter()
            .zip(self.scene.elements.iter().filter(|fields| !deleted(fields)))
            .enumerate()
            .filter_map(|(order, (item, fields))| {
                item.locked.then_some((&item.id, (order, fields)))
            })
            .collect::<HashMap<_, _>>();
        for (item, fields) in next
            .drawing
            .elements
            .iter()
            .zip(next.scene.elements.iter().filter(|fields| !deleted(fields)))
        {
            if let Some((_, original)) = protected.remove(&item.id) {
                ensure!(
                    original == fields,
                    "This edit would change locked element {}.",
                    item.id.0
                );
            }
        }
        if let Some((id, _)) = protected.into_iter().min_by_key(|(_, (order, _))| *order) {
            bail!("This edit would remove locked element {}.", id.0);
        }
        Ok(())
    }

    pub fn insert_image(
        &self,
        assets: &CanvasAssets,
        bytes: &[u8],
        mime: CanvasImageMime,
        bounds: CanvasRect,
    ) -> Result<Self> {
        validate_box(bounds)?;
        self.place_image(
            assets.store(bytes)?,
            mime,
            CanvasRaster::encoded_size(bytes).ok(),
            bounds,
        )
    }

    pub(super) fn place_image(
        &self,
        digest: CanvasAssetDigest,
        mime: CanvasImageMime,
        raster_size: Option<[u32; 2]>,
        bounds: CanvasRect,
    ) -> Result<Self> {
        validate_box(bounds)?;
        let mut next = self.clone();
        let scene = Arc::make_mut(&mut next.scene);
        let fields = scene.image_record(digest, mime, raster_size, bounds)?;
        let item = CanvasElement::read(&fields)?;
        next.push(fields)?;
        Arc::make_mut(&mut next.drawing).elements.push(item);
        Ok(next)
    }

    fn rebuild(&mut self, base: &Self, update_edges: bool) -> Result<()> {
        let cache = CanvasElementCache::new(base);
        if update_edges {
            super::JsonCanvas::reattach(Arc::make_mut(&mut self.scene), &self.drawing, &cache)?;
        }
        let mut drawing = CanvasDrawing::project(&self.scene, &cache)?;
        let scene = Arc::make_mut(&mut self.scene);
        drawing.move_labels(&self.drawing, scene)?;
        reconcile(&self.drawing, &drawing, scene)?;
        self.drawing = Arc::new(drawing);
        Ok(())
    }

    pub(super) fn insert_clip(&mut self, clip: CanvasClipboard, delta: [f64; 2]) -> Result<()> {
        let base = self.clone();
        let first = self.drawing.elements.len();
        clip.append(Arc::make_mut(&mut self.scene), delta)?;
        self.rebuild(&base, false)?;
        self.selection = self.drawing.elements[first..]
            .iter()
            .filter(|item| item.label.is_none() && !item.locked)
            .map(|item| item.id.clone())
            .collect();
        self.merge_pasted_nodes(first)
    }

    /// JSON Canvas stores nodes and edges in distinct arrays. When both
    /// inputs have that layout, put the new nodes atop the existing nodes
    /// and preserve the edge order. Never restack a mixed drawing or a
    /// deliberate interleaving from a previous layer edit.
    fn merge_pasted_nodes(&mut self, first: usize) -> Result<()> {
        fn node_count(items: &[CanvasElement]) -> Option<usize> {
            let count = items.iter().take_while(|e| e.json_node.is_some()).count();
            items[count..].iter().all(|e| e.json_edge).then_some(count)
        }

        let (before, pasted) = self.drawing.elements.split_at(first);
        let Some(edge) = node_count(before).filter(|&n| n < before.len()) else {
            return Ok(());
        };
        let Some(added) = node_count(pasted).filter(|&n| n > 0) else {
            return Ok(());
        };
        let base = self.clone();
        let scene = Arc::make_mut(&mut self.scene);
        let live = scene
            .elements
            .iter()
            .enumerate()
            .filter_map(|(i, fields)| (!deleted(fields)).then_some(i))
            .collect::<Vec<_>>();
        let start = live[edge];
        let end = live[first + added - 1];
        scene.elements[start..=end].rotate_left(live[first] - start);
        self.rebuild(&base, false)
    }

    fn push(&mut self, fields: SceneFields) -> Result<()> {
        let id = string(&fields, "id").ok_or_else(|| eyre!("Missing new element ID"))?;
        self.selection = vec![ExcalidrawElementId(id)];
        Arc::make_mut(&mut self.scene).elements.push(fields.into());
        Ok(())
    }

    fn apply_one(
        &mut self,
        action: &CanvasAction,
        base: &Self,
        size: &mut dyn FnMut(&CanvasAsset) -> Result<[u32; 2]>,
    ) -> Result<()> {
        match action {
            CanvasAction::Reveal { id } => {
                let element = self
                    .drawing
                    .element(id)
                    .ok_or_else(|| eyre!("No visible canvas element with ID {}", id.0))?;
                self.viewport.reveal(element)?;
                return Ok(());
            }
            CanvasAction::View { viewport } => {
                viewport.validate()?;
                self.viewport = *viewport;
                return Ok(());
            }
            CanvasAction::Fit { selection, zoom_in } => {
                let target = if *selection {
                    self.drawing.selected_bounds(&self.selection)
                } else {
                    self.drawing.bounds()
                };
                if let Some(bounds) = target {
                    self.viewport.fit(bounds, *zoom_in);
                }
                return Ok(());
            }
            CanvasAction::Select { ids } | CanvasAction::SelectGroups { ids } => {
                let index = (ids.len() > 1).then(|| {
                    self.drawing
                        .elements
                        .iter()
                        .map(|item| (&item.id, item))
                        .collect::<HashMap<_, _>>()
                });
                let find = |id: &ExcalidrawElementId| match &index {
                    Some(index) => index.get(id).copied(),
                    None => self.drawing.element(id),
                };
                let mut seen = HashSet::new();
                let mut selected = HashSet::new();
                self.selection.clear();
                for id in ids {
                    let item = find(id).ok_or_else(|| eyre!("Missing element {}", id.0))?;
                    ensure!(
                        seen.insert(id) && !item.locked,
                        "Locked or repeated element {}",
                        id.0
                    );
                    let owner = item.selection_id();
                    if item.label.is_some() {
                        ensure!(
                            find(owner).is_some_and(|e| !e.locked),
                            "Locked text container {}",
                            owner.0
                        );
                    }
                    if selected.insert(owner) {
                        self.selection.push(owner.clone());
                    }
                }
                if matches!(action, CanvasAction::SelectGroups { .. }) {
                    self.drawing.include_groups(&mut self.selection);
                }
                return Ok(());
            }
            CanvasAction::SelectArea {
                bounds,
                extend,
                individual,
            } => {
                bounds.validate()?;
                let mut ids = if *extend {
                    self.selection.clone()
                } else {
                    Vec::new()
                };
                ids.extend(
                    self.drawing
                        .elements
                        .iter()
                        .filter(|e| !e.locked && bounds.intersects(e.visible_bounds()))
                        .map(|e| e.id.clone()),
                );
                // A label may intersect the box even though its owner is
                // locked. Normalize the same way as reopening a selection.
                self.restore_selection(&ids);
                if !*individual {
                    self.drawing.include_groups(&mut self.selection);
                }
                return Ok(());
            }
            CanvasAction::SelectAll => {
                self.selection = self
                    .drawing
                    .elements
                    .iter()
                    .filter(|e| !e.locked && e.label.is_none())
                    .map(|e| e.id.clone())
                    .collect();
                return Ok(());
            }
            CanvasAction::Shape { kind, bounds } => {
                ensure!(kind.is_shape(), "Choose rectangle, ellipse or diamond");
                validate_box(*bounds)?;
                let mut record = new_record(*kind, *bounds)?;
                if *kind != CanvasElementKind::Ellipse {
                    rounding(&mut record, *kind, true)?;
                }
                self.push(record)?;
            }
            CanvasAction::Branch { direction, count } => {
                let start = self.drawing.elements.len();
                let (records, parent) = direction.records(self, *count)?;
                Arc::make_mut(&mut self.scene).elements.extend(records);
                self.rebuild(base, false)?;
                let added = &self.drawing.elements[start..];
                let child = added
                    .first()
                    .ok_or_else(|| eyre!("Missing new flowchart node"))?;
                self.selection = vec![child.id.clone()];
                let extent = added
                    .iter()
                    .fold(parent, |b, item| b.union(item.visible_bounds()));
                let view = self.viewport.bounds();
                if !view.contains([extent.x, extent.y]) || !view.contains(extent.end()) {
                    let zoom = self.viewport.zoom;
                    self.viewport.fit(extent, true);
                    self.viewport.zoom = self.viewport.zoom.min(zoom);
                    self.viewport.validate()?;
                }
                return Ok(());
            }
            CanvasAction::Path {
                kind,
                points,
                curved,
                bind,
            } => {
                ensure!(kind.is_path(), "Choose arrow, line or freedraw");
                let mut record = new_record(*kind, CanvasRect::default())?;
                if *bind && *kind == CanvasElementKind::Arrow {
                    let mut snapped = points.clone();
                    let bindings = self
                        .drawing
                        .snap_arrow(&mut snapped, self.viewport.zoom, None);
                    for (key, binding) in BINDING_KEYS.into_iter().zip(bindings) {
                        if let Some(binding) = binding {
                            binding.write(&mut record, key)?;
                        }
                    }
                    path_geometry(&mut record, &snapped)?;
                } else {
                    path_geometry(&mut record, points)?;
                }
                if *kind == CanvasElementKind::Arrow {
                    set(&mut record, "endArrowhead", &ExcalidrawArrowhead::Arrow)?;
                    set(&mut record, "elbowed", &false)?;
                }
                if *kind == CanvasElementKind::Freedraw {
                    set(&mut record, "simulatePressure", &true)?;
                    set(&mut record, "pressures", &Vec::<f64>::new())?;
                } else {
                    rounding(&mut record, *kind, *curved)?;
                }
                self.push(record)?;
            }
            CanvasAction::Text { at, text } => {
                let mut record = text_record(*at, 20.)?;
                text_geometry(&mut record, text)?;
                self.push(record)?;
            }
            CanvasAction::Reference { at, address } => {
                let mut record = text_record(*at, 16.)?;
                let [width, height] = CanvasCard::RESOURCE_SIZE;
                set(&mut record, "width", &width)?;
                set(&mut record, "height", &height)?;
                set(&mut record, "autoResize", &false)?;
                set(&mut record, "strokeColor", &"#1864ab")?;
                set_reference(&mut record, address)?;
                self.push(record)?;
            }
            CanvasAction::Label { text } => self.change_label(Some(text), base, None)?,
            CanvasAction::UnbindLabel => self.change_label(None, base, None)?,
            CanvasAction::SetFont { family } => {
                let mut targets = base.selected_text().peekable();
                ensure!(
                    targets.peek().is_some(),
                    "Select unlocked text or a labelled shape"
                );
                for (owner, item) in targets {
                    if item.typeface == *family {
                        continue;
                    }
                    if let Some(label) = &item.label {
                        // Label reflow may resize only this owner and its attached arrows.
                        self.selection = vec![owner.id.clone()];
                        self.change_label(Some(&label.original), base, Some(*family))?;
                    } else {
                        let text = item.text.as_deref().ok_or_else(|| eyre!("No text"))?;
                        let index = self.record_index(&item.id)?;
                        Arc::make_mut(&mut self.scene).elements[index].edit(|fields| {
                            set(fields, "fontFamily", &(*family as u8))?;
                            text_geometry(fields, text)
                        })?;
                    }
                }
                self.selection.clone_from(&base.selection);
            }
            CanvasAction::Resize { bounds } => {
                validate_box(*bounds)?;
                let owner = self
                    .selected()
                    .ok_or_else(|| eyre!("Select exactly one element"))?;
                let bounds = self.drawing.fit_label(owner, *bounds)?;
                self.edit_selection(&CanvasAction::Resize { bounds }, None)?;
            }
            CanvasAction::Crop { .. } | CanvasAction::PanCrop { .. } | CanvasAction::ResetCrop => {
                let (item, asset) = self
                    .crop_target()
                    .ok_or_else(|| eyre!("Select one unlocked embedded raster image to crop"))?;
                let source = size(asset)?;
                let crop = CanvasImageCrop::resolve(item, source, action)?;
                if !crop.changes(item) {
                    return Ok(());
                }
                let bounds = crop.bounds();
                self.edit_selection(&CanvasAction::Resize { bounds }, Some(crop))?;
            }
            CanvasAction::Group | CanvasAction::Ungroup => {
                let outer = matches!(action, CanvasAction::Group).then(CanvasGroupId::fresh);
                CanvasGroupSelection::read(&self.drawing, &self.selection).apply(
                    Arc::make_mut(&mut self.scene),
                    &self.drawing,
                    outer,
                )?;
            }
            CanvasAction::Align { direction } => {
                direction.apply(
                    Arc::make_mut(&mut self.scene),
                    &self.drawing,
                    &self.selection,
                )?;
            }
            CanvasAction::Distribute { direction } => {
                direction.apply(
                    Arc::make_mut(&mut self.scene),
                    &self.drawing,
                    &self.selection,
                )?;
            }
            CanvasAction::Layer { direction } => {
                direction.apply(
                    Arc::make_mut(&mut self.scene),
                    &self.drawing,
                    &self.selection,
                )?;
            }
            CanvasAction::Duplicate { delta } => {
                return self.insert_clip(CanvasClipboard::copy(self)?, *delta);
            }
            CanvasAction::PasteStyle { style } => {
                style.validate()?;
                self.edit_selection(action, None)?;
            }
            CanvasAction::Move { .. }
            | CanvasAction::Delete
            | CanvasAction::Arrowhead { .. }
            | CanvasAction::Style { .. }
            | CanvasAction::SetPoint { .. }
            | CanvasAction::InsertPoint { .. }
            | CanvasAction::RemovePoint { .. }
            | CanvasAction::SetReference { .. }
            | CanvasAction::SetCard { .. }
            | CanvasAction::FlipImage { .. }
            | CanvasAction::SetText { .. } => self.edit_selection(action, None)?,
        }
        let update_edges = matches!(
            action,
            CanvasAction::Move { .. }
                | CanvasAction::Align { .. }
                | CanvasAction::Distribute { .. }
                | CanvasAction::Resize { .. }
                | CanvasAction::Crop { .. }
                | CanvasAction::ResetCrop
                | CanvasAction::Delete
        );
        self.rebuild(base, update_edges)
    }

    /// Upstream redraws pasted labels. Limit reflow to overflow, keep the
    /// original wording, and use the normal edit path for connected arrows.
    pub(super) fn fit_clipboard(scene: CanvasScene) -> Result<(CanvasScene, [f64; 2])> {
        let mut incoming = Self::open(scene)?;
        // Reflow is optional when placing a copy. Keep the sender's label
        // geometry if expanding a box could displace a protected connector
        // or its locked label. Explicit edits still enforce all locks.
        let mut fixed = incoming
            .drawing
            .elements
            .iter()
            .filter(|e| e.locked)
            .filter_map(|e| e.label.as_ref().map(|label| &label.container_id))
            .collect::<HashSet<_>>();
        for edge in incoming
            .drawing
            .elements
            .iter()
            .filter(|item| item.kind == CanvasElementKind::Arrow)
        {
            if edge.locked || edge.fixed_route || edge.angle != 0. || fixed.contains(&edge.id) {
                fixed.extend(edge.bindings.iter().flatten().map(|b| &b.element_id));
            }
        }
        let owners = incoming
            .drawing
            .elements
            .iter()
            .filter(|item| item.can_label() && !item.locked && !fixed.contains(&item.id))
            .map(|item| (&item.id, item))
            .collect::<HashMap<_, _>>();
        let changes = incoming
            .drawing
            .elements
            .iter()
            .filter(|item| !item.locked)
            .filter_map(|item| {
                let label = item.label.as_ref()?;
                let owner = owners.get(&label.container_id)?;
                item.label_overflows(owner)
                    .then(|| (owner.id.clone(), label.original.clone()))
            })
            .collect::<Vec<_>>();
        for (id, text) in changes {
            if !text.trim().is_empty() {
                incoming.selection = vec![id];
                incoming = incoming.apply(&[CanvasAction::Label { text }])?;
            }
        }
        let center = incoming
            .drawing
            .bounds()
            .ok_or_else(|| eyre!("No visible elements on the clipboard"))?
            .center();
        Ok((Arc::unwrap_or_clone(incoming.scene), center))
    }

    /// Resolve a projected element back to its original row. Imported
    /// tombstones stay in place and never claim a visible element's ID.
    pub(super) fn record_index(&self, id: &ExcalidrawElementId) -> Result<usize> {
        self.scene
            .elements
            .iter()
            .enumerate()
            .filter(|(_, row)| !deleted(row))
            .zip(&self.drawing.elements)
            .find_map(|((index, _), item)| (item.id == *id).then_some(index))
            .ok_or_else(|| eyre!("Missing visible element {}", id.0))
    }

    fn change_label(
        &mut self,
        value: Option<&str>,
        base: &Self,
        family: Option<CanvasTypeface>,
    ) -> Result<()> {
        let mut owner = self
            .selected()
            .filter(|e| e.can_label() && !e.locked)
            .cloned()
            .ok_or_else(|| eyre!("Select a rectangle, ellipse, diamond or arrow to label"))?;
        let existing = self.drawing.label_for(&owner.id).cloned();
        ensure!(
            !existing.as_ref().is_some_and(|e| e.locked),
            "The label is locked"
        );
        let Some(text) = value.filter(|v| !v.trim().is_empty()) else {
            let item = existing.ok_or_else(|| eyre!("This element has no label"))?;
            let index = self.record_index(&item.id)?;
            let row = &mut Arc::make_mut(&mut self.scene).elements[index];
            if value.is_none() {
                row.edit(|fields| {
                    item.write_label(fields)?;
                    set(fields, "containerId", &Option::<String>::None)?;
                    set(fields, "labelPosition", &Option::<f64>::None)
                })?;
                self.selection = vec![item.id];
            } else {
                row.edit(|fields| set(fields, "isDeleted", &true))?;
            }
            return Ok(());
        };
        let value = text;
        if family.is_none()
            && existing.as_ref().is_some_and(|item| {
                item.label
                    .as_ref()
                    .is_some_and(|label| label.original == value)
                    && !item.label_overflows(&owner)
            })
        {
            return Ok(());
        }
        let (font, line) = existing
            .as_ref()
            .map_or((20., 1.25), |item| (item.font_size, item.line_height));
        let (layout, bounds) = CanvasTextLayout::for_container(
            owner.kind,
            owner.bounds,
            value,
            font,
            line,
            family
                .or_else(|| existing.as_ref().map(|e| e.typeface))
                .unwrap_or_default(),
        )?;
        if bounds != owner.bounds {
            // Expanding the box also moves its connected arrow endpoints.
            self.edit_selection(&CanvasAction::Resize { bounds }, None)?;
            self.rebuild(base, true)?;
            owner.bounds = bounds;
        }
        let write = |fields: &mut SceneFields| -> Result<()> {
            if let Some(family) = family {
                set(fields, "fontFamily", &(family as u8))?;
            }
            set(fields, "text", &layout.text)?;
            set(fields, "originalText", &value)?;
            set(fields, "width", &layout.width)?;
            set(fields, "height", &layout.height)?;
            let mut item = CanvasElement::read(fields)?;
            item.place_label(&owner);
            item.write_label(fields)
        };
        if let Some(item) = existing {
            let index = self.record_index(&item.id)?;
            Arc::make_mut(&mut self.scene).elements[index].edit(write)?;
        } else {
            let index = self.record_index(&owner.id)?;
            let scene = Arc::make_mut(&mut self.scene);
            let mut fields = new_record(CanvasElementKind::Text, bounds)?;
            for key in ["frameId", "groupIds", "opacity"] {
                if let Some(value) = scene.elements[index].get(key) {
                    fields.insert(key.to_owned(), value.clone());
                }
            }
            set(&mut fields, "fontFamily", &2)?;
            set(&mut fields, "fontSize", &font)?;
            set(&mut fields, "lineHeight", &line)?;
            set(&mut fields, "textAlign", &"center")?;
            set(&mut fields, "verticalAlign", &"middle")?;
            set(&mut fields, "autoResize", &true)?;
            set(&mut fields, "containerId", &owner.id)?;
            let background = super::canvas_rgba(&owner.fill)
                .filter(|rgba| rgba[3] > 127)
                .or_else(|| super::canvas_rgba(&self.drawing.background));
            if let Some([r, g, b, _]) = background
                && 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) < 125000
            {
                set(&mut fields, "strokeColor", &"#ffffff")?;
            }
            if owner.kind == CanvasElementKind::Arrow {
                set(&mut fields, "labelPosition", &0.5)?;
            }
            write(&mut fields)?;
            scene.elements.insert(index + 1, fields.into());
        }
        Ok(())
    }

    fn edit_selection(
        &mut self,
        action: &CanvasAction,
        crop: Option<CanvasImageCrop>,
    ) -> Result<()> {
        ensure!(
            !self.selection.is_empty(),
            "Select at least one element first"
        );
        if matches!(
            action,
            CanvasAction::SetPoint { .. }
                | CanvasAction::InsertPoint { .. }
                | CanvasAction::RemovePoint { .. }
                | CanvasAction::SetReference { .. }
                | CanvasAction::SetCard { .. }
                | CanvasAction::SetText { .. }
                | CanvasAction::FlipImage { .. }
                | CanvasAction::Resize { .. }
        ) {
            ensure!(self.selection.len() == 1, "Select exactly one element");
        }
        let mut selected: HashSet<_> = self.selection.iter().map(|id| id.0.as_str()).collect();
        if matches!(
            action,
            CanvasAction::Delete
                | CanvasAction::Style {
                    opacity: Some(_),
                    ..
                }
        ) || matches!(action, CanvasAction::PasteStyle {style} if style.has_label())
        {
            for item in &self.drawing.elements {
                if let Some(label) = &item.label
                    && selected.contains(label.container_id.0.as_str())
                {
                    selected.insert(item.id.0.as_str());
                }
            }
        }
        let scene = Arc::make_mut(&mut self.scene);
        if matches!(action, CanvasAction::Move { .. }) {
            // JSON Canvas edges are positioned by their nodes. Moving a
            // connector without a target must never detach its bindings.
            for edge in self.drawing.elements.iter().filter(|item| item.json_edge) {
                selected.remove(edge.id.0.as_str());
            }
            ensure!(
                !selected.is_empty(),
                "Move a connected node to reposition a JSON Canvas edge"
            );
        }
        let mut found = 0;
        // The projection and live scene are in the same stacking order.
        for (fields, item) in scene
            .elements
            .iter_mut()
            .filter(|fields| !deleted(fields))
            .zip(&self.drawing.elements)
        {
            if !selected.contains(item.id.0.as_str()) {
                item.adjust_connections(fields, &self.drawing, action, &selected)?;
                continue;
            }
            ensure!(!item.locked, "Cannot edit a locked element");
            found += 1;
            fields.edit(|fields| match action {
                CanvasAction::Move { delta } => {
                    if *delta != [0., 0.] {
                        item.detach(fields, |target| !selected.contains(target))?;
                    }
                    translate(fields, *delta)
                }
                CanvasAction::Delete => set(fields, "isDeleted", &true),
                CanvasAction::FlipImage { axis } => axis.apply(item, fields),
                CanvasAction::Resize { bounds } => {
                    validate_box(*bounds)?;
                    ensure!(!item.kind.is_path(), "Edit path points directly");
                    if let Some(crop) = crop {
                        crop.write(fields)?;
                        if *bounds == item.bounds {
                            return Ok(());
                        }
                    }
                    set(fields, "x", &bounds.x)?;
                    set(fields, "y", &bounds.y)?;
                    set(fields, "width", &bounds.width)?;
                    set(fields, "height", &bounds.height)?;
                    if item.kind == CanvasElementKind::Text {
                        set(fields, "autoResize", &false)?;
                        if let Some(address) = item.resource_address() {
                            wrap_reference(fields, address)?;
                        }
                    }
                    Ok(())
                }
                CanvasAction::InsertPoint { index, at } => {
                    path_geometry(fields, &item.with_bend(*index, *at)?.points)
                }
                CanvasAction::RemovePoint { index } => {
                    path_geometry(fields, &item.without_bend(*index)?)
                }
                CanvasAction::SetPoint { index, at, bind } => {
                    ensure!(
                        !item.fixed_route,
                        "Individual points of a fixed route cannot be moved"
                    );
                    let mut points = item.points.clone();
                    let point = points
                        .get_mut(*index)
                        .ok_or_else(|| eyre!("Unknown path point {index}"))?;
                    *point = *at;
                    let last = points.len() - 1;
                    if item.kind == CanvasElementKind::Arrow
                        && !item.json_edge
                        && (*index == 0 || *index == last)
                    {
                        let side = usize::from(*index != 0);
                        let key = BINDING_KEYS[side];
                        let binding = if *bind && item.angle == 0. {
                            self.drawing
                                .snap_arrow(&mut points, self.viewport.zoom, Some(*index))[side]
                                .take()
                        } else {
                            None
                        };
                        if let Some(binding) = binding {
                            binding.write(fields, key)?;
                        } else if item.bindings[side].is_some() {
                            set(fields, key, &binding)?;
                        }
                    }
                    path_geometry(fields, &points)
                }
                CanvasAction::SetCard { presentation } => {
                    ensure!(
                        item.can_edit_reference(),
                        "Select one editable CT reference"
                    );
                    let mut data = custom_data(fields)?.unwrap_or_default();
                    if presentation == &Default::default() {
                        data.remove("ctCard");
                    } else {
                        set(&mut data, "ctCard", presentation)?;
                    }
                    set(fields, "customData", &data)
                }
                CanvasAction::SetReference { address } => {
                    ensure!(
                        item.can_edit_reference(),
                        "Select one editable CT reference"
                    );
                    if item.resource_address() == Some(address.as_str()) {
                        return Ok(());
                    }
                    if item.json_node.is_some() {
                        super::JsonCanvas::set_content(fields, item, address.as_str())?;
                    }
                    set_reference(fields, address)
                }
                CanvasAction::SetText { text } => {
                    ensure!(
                        item.can_edit_text(),
                        "Select editable text or a JSON Canvas caption"
                    );
                    if item.json_edge || item.json_node.is_some() {
                        super::JsonCanvas::set_content(fields, item, text)
                    } else {
                        text_geometry(fields, text)
                    }
                }
                CanvasAction::Arrowhead { at, shape } => {
                    ensure!(
                        item.kind == CanvasElementKind::Arrow,
                        "Select only arrows to change arrowheads"
                    );
                    set(fields, at.key(), shape)
                }
                CanvasAction::PasteStyle { style } => style.write(item, fields),
                CanvasAction::Style {
                    stroke,
                    fill,
                    weight,
                    pattern,
                    rounded,
                    opacity,
                } => {
                    if let Some(percent) = opacity {
                        set(fields, "opacity", percent)?;
                        // Excalidraw changes opacity on the attached text too.
                        // Only the owner should receive other style properties.
                        if item.label.is_some() {
                            return Ok(());
                        }
                    }
                    for (name, value) in [("strokeColor", stroke), ("backgroundColor", fill)] {
                        if let Some(color) = value {
                            ensure!(
                                color == "transparent"
                                    || (color.len() == 7
                                        && color.starts_with('#')
                                        && color[1..].bytes().all(|b| b.is_ascii_hexdigit())),
                                "Use #RRGGBB or transparent"
                            );
                            set(fields, name, color)?;
                        }
                    }
                    if let Some(weight) = weight {
                        ensure!(
                            weight.is_finite() && *weight > 0.,
                            "Stroke width must be positive and finite"
                        );
                        set(fields, "strokeWidth", weight)?;
                    }
                    if let Some(pattern) = pattern {
                        ensure!(
                            item.can_style_stroke(),
                            "Select only shapes or paths to change the stroke pattern"
                        );
                        set(fields, "strokeStyle", pattern)?;
                    }
                    if let Some(on) = rounded {
                        ensure!(
                            item.can_round(),
                            "Element {} does not support sharp or round corners",
                            item.id.0
                        );
                        rounding(fields, item.kind, *on)?;
                    }
                    Ok(())
                }
                _ => Err(eyre!("Unsupported selection edit")),
            })?;
        }
        ensure!(found == selected.len(), "Selection changed before the edit");
        if matches!(action, CanvasAction::Delete) {
            self.selection.clear();
        }
        Ok(())
    }
}

pub(super) fn validate_box(bounds: CanvasRect) -> Result<()> {
    bounds.validate()?;
    ensure!(
        bounds.width > 0. && bounds.height > 0.,
        "Shape must have positive dimensions"
    );
    Ok(())
}

pub(super) fn nonce() -> u32 {
    (Uuid::new_v4().as_u128() as u32) & 0x7fff_ffff
}

pub(super) fn new_record(kind: CanvasElementKind, bounds: CanvasRect) -> Result<SceneFields> {
    bounds.validate()?;
    let mut base = ExcalidrawElementBase::new(
        ExcalidrawElementId(Uuid::new_v4().simple().to_string()),
        bounds.x,
        bounds.y,
        bounds.width,
        bounds.height,
    );
    base.stroke_width = 2.;
    base.version_nonce = nonce();
    base.seed = nonce();
    base.updated = Timestamp::now().as_millisecond().try_into()?;
    let mut fields = facet_json::from_str(&facet_json::to_string(&base)?)?;
    set(&mut fields, "type", &kind)?;
    set(&mut fields, "created", &base.updated)?;
    Ok(fields)
}

pub(super) fn path_geometry(fields: &mut SceneFields, points: &[[f64; 2]]) -> Result<()> {
    ensure!(
        points.len() >= 2 && points.iter().flatten().all(|n| n.is_finite()),
        "A path needs at least two finite points"
    );
    let bounds = CanvasRect::enclosing(points).ok_or_else(|| eyre!("Path has no points"))?;
    bounds.validate()?;
    ensure!(
        bounds.width > 0. || bounds.height > 0.,
        "Path must have length"
    );
    let [x, y] = points[0];
    set(fields, "x", &x)?;
    set(fields, "y", &y)?;
    set(fields, "width", &bounds.width)?;
    set(fields, "height", &bounds.height)?;
    let local: Vec<_> = points.iter().map(|[px, py]| [px - x, py - y]).collect();
    set(fields, "points", &local)
}

pub(super) fn translate(fields: &mut SceneFields, delta: [f64; 2]) -> Result<()> {
    for (key, offset) in ["x", "y"].into_iter().zip(delta) {
        let value = coordinate(fields, key).ok_or_else(|| eyre!("Missing {key}"))? + offset;
        ensure!(value.is_finite(), "Invalid translation");
        set(fields, key, &value)?;
    }
    Ok(())
}

fn text_record([x, y]: [f64; 2], size: f64) -> Result<SceneFields> {
    let mut record = new_record(
        CanvasElementKind::Text,
        CanvasRect {
            x,
            y,
            ..Default::default()
        },
    )?;
    set(&mut record, "fontSize", &size)?;
    set(&mut record, "fontFamily", &2)?;
    set(&mut record, "textAlign", &"left")?;
    set(&mut record, "verticalAlign", &"top")?;
    set(&mut record, "autoResize", &true)?;
    set(&mut record, "lineHeight", &1.25)?;
    Ok(record)
}

fn set_reference(fields: &mut SceneFields, address: &CanvasResourceAddress) -> Result<()> {
    let mut data = custom_data(fields)?.unwrap_or_default();
    set(&mut data, "ctReference", address)?;
    set(fields, "customData", &data)?;
    wrap_reference(fields, address.as_str())
}

/// Keep an ordinary Excalidraw text element readable outside CT. A legacy
/// auto-sized reference can still grow to fit its new address.
fn wrap_reference(fields: &mut SceneFields, address: &str) -> Result<()> {
    if token(fields, "autoResize") != Some("false") {
        return text_geometry(fields, address);
    }
    let size = number(fields, "fontSize").unwrap_or(20.);
    let height = number(fields, "lineHeight").unwrap_or(1.25);
    let width = number(fields, "width").ok_or_else(|| eyre!("Missing reference width"))?;
    let layout = CanvasTextLayout::measure(address, size, height, width)?;
    set(fields, "text", &layout.text)?;
    set(fields, "originalText", &address)
}

fn text_geometry(fields: &mut SceneFields, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        bail!("Text cannot be empty");
    }
    let size = number(fields, "fontSize").unwrap_or(20.);
    let line_height = number(fields, "lineHeight").unwrap_or(1.25);
    if token(fields, "autoResize") != Some("false") {
        let layout = CanvasTextLayout::measure_in(
            text,
            size,
            line_height,
            f64::INFINITY,
            CanvasTypeface::from_id(number(fields, "fontFamily")),
        )?;
        set(fields, "width", &layout.width)?;
        set(fields, "height", &layout.height)?;
    }
    set(fields, "text", &text)?;
    set(fields, "originalText", &text)
}

pub(super) fn rounding(fields: &mut SceneFields, kind: CanvasElementKind, on: bool) -> Result<()> {
    // Keep the legacy spelling in sync. Some files still have both keys.
    if matches!(
        token(fields, "strokeSharpness"),
        Some("\"round\"" | "\"sharp\"")
    ) {
        set(
            fields,
            "strokeSharpness",
            &if on { "round" } else { "sharp" },
        )?;
    }
    if on {
        let mut radius = SceneFields::new();
        set(
            &mut radius,
            "type",
            &(if kind == CanvasElementKind::Rectangle {
                3
            } else {
                2
            }),
        )?;
        set(fields, "roundness", &radius)
    } else {
        set(fields, "roundness", &Option::<u8>::None)
    }
}

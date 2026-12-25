use super::CanvasAction;
use super::CanvasAsset;
use super::CanvasAssets;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasViewport;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_connections::reconcile;
use crate::ExcalidrawElementBase;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::edit;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

/// A point-in-time editor session. Document geometry and opaque fields stay in
/// sync through a single mutation boundary. View changes share both payloads.
#[derive(Clone, Debug)]
pub struct CanvasDocument {
    scene: Arc<CanvasScene>,
    drawing: Arc<CanvasDrawing>,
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
            viewport,
            selection: Vec::new(),
        })
    }

    pub fn scene(&self) -> &CanvasScene {
        &self.scene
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

    /// Return a complete new state or leave the old one untouched on failure.
    pub fn apply(&self, actions: &[CanvasAction]) -> Result<Self> {
        let mut next = self.clone();
        for action in actions {
            next.apply_one(action)?;
        }
        Ok(next)
    }

    pub fn insert_image(
        &self,
        assets: &CanvasAssets,
        bytes: &[u8],
        mime: &str,
        bounds: CanvasRect,
    ) -> Result<Self> {
        ensure!(
            matches!(mime, "image/png" | "image/jpeg" | "image/svg+xml"),
            "Unsupported image MIME type"
        );
        validate_box(bounds)?;
        self.place_image(assets.store(bytes)?, mime, bounds)
    }

    pub(super) fn place_image(
        &self,
        digest: String,
        mime: &str,
        bounds: CanvasRect,
    ) -> Result<Self> {
        validate_box(bounds)?;
        let mut next = self.clone();
        let scene = Arc::make_mut(&mut next.scene);
        let file_id = scene
            .files
            .iter()
            .find(|(_, f)| f.digest() == Some(&digest))
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| Uuid::new_v4().simple().to_string());
        if !scene.files.contains_key(&file_id) {
            scene
                .files
                .insert(file_id.clone(), CanvasAsset::new(&file_id, digest, mime)?);
        }
        let mut fields = new_record(CanvasElementKind::Image, bounds)?;
        set(&mut fields, "fileId", &file_id)?;
        set(&mut fields, "status", &"saved")?;
        set(&mut fields, "scale", &[1, 1])?;
        let item = CanvasElement::read(&fields)?;
        next.push(fields)?;
        Arc::make_mut(&mut next.drawing).elements.push(item);
        Ok(next)
    }

    fn rebuild(&mut self) -> Result<()> {
        let drawing = CanvasDrawing::read(&self.scene)?;
        reconcile(&self.drawing, &drawing, Arc::make_mut(&mut self.scene))?;
        self.drawing = Arc::new(drawing);
        Ok(())
    }

    fn push(&mut self, fields: SceneFields) -> Result<()> {
        let id = string(&fields, "id").ok_or_else(|| eyre!("Missing new element ID"))?;
        self.selection = vec![ExcalidrawElementId(id)];
        Arc::make_mut(&mut self.scene).elements.push(fields);
        Ok(())
    }

    fn apply_one(&mut self, action: &CanvasAction) -> Result<()> {
        match action {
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
            CanvasAction::Select { ids } => {
                let mut seen = HashSet::new();
                for id in ids {
                    ensure!(
                        seen.insert(id) && self.drawing.element(id).is_some_and(|e| !e.locked),
                        "Missing, locked or repeated element {}",
                        id.0
                    );
                }
                self.selection = ids.clone();
                return Ok(());
            }
            CanvasAction::SelectAll => {
                self.selection = self
                    .drawing
                    .elements
                    .iter()
                    .filter(|e| !e.locked)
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
                    set(&mut record, "endArrowhead", &"arrow")?;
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
            CanvasAction::Text { at, text } | CanvasAction::Reference { at, address: text } => {
                let mut record = new_record(
                    CanvasElementKind::Text,
                    CanvasRect {
                        x: at[0],
                        y: at[1],
                        ..Default::default()
                    },
                )?;
                set(&mut record, "fontSize", &20.)?;
                set(&mut record, "fontFamily", &2)?;
                set(&mut record, "textAlign", &"left")?;
                set(&mut record, "verticalAlign", &"top")?;
                set(&mut record, "autoResize", &true)?;
                set(&mut record, "lineHeight", &1.25)?;
                text_geometry(&mut record, text)?;
                if matches!(action, CanvasAction::Reference { .. }) {
                    let mut data = SceneFields::new();
                    set(&mut data, "ctReference", text)?;
                    set(&mut record, "customData", &data)?;
                    set(&mut record, "strokeColor", &"#1864ab")?;
                }
                self.push(record)?;
            }
            CanvasAction::Move { .. }
            | CanvasAction::Delete
            | CanvasAction::Duplicate { .. }
            | CanvasAction::Style { .. }
            | CanvasAction::SetPoint { .. }
            | CanvasAction::SetText { .. }
            | CanvasAction::Resize { .. } => self.edit_selection(action)?,
        }
        if matches!(
            action,
            CanvasAction::Move { .. } | CanvasAction::Resize { .. } | CanvasAction::Delete
        ) {
            super::JsonCanvas::reattach(Arc::make_mut(&mut self.scene))?;
        }
        self.rebuild()
    }

    fn edit_selection(&mut self, action: &CanvasAction) -> Result<()> {
        ensure!(
            !self.selection.is_empty(),
            "Select at least one element first"
        );
        if matches!(
            action,
            CanvasAction::SetPoint { .. }
                | CanvasAction::SetText { .. }
                | CanvasAction::Resize { .. }
        ) {
            ensure!(self.selection.len() == 1, "Select exactly one element");
        }
        let selected: HashSet<_> = self.selection.iter().map(|id| id.0.as_str()).collect();
        let scene = Arc::make_mut(&mut self.scene);
        let mut copies = Vec::new();
        let mut copy_ids = Vec::new();
        let mut found = 0;
        let mut duplicate_ids = HashMap::new();
        if matches!(action, CanvasAction::Duplicate { .. }) {
            for id in &selected {
                duplicate_ids.insert(
                    *id,
                    ExcalidrawElementId(Uuid::new_v4().simple().to_string()),
                );
            }
        }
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
            if let CanvasAction::Duplicate { delta } = action {
                let mut copy = fields.clone();
                let id = duplicate_ids
                    .get(item.id.0.as_str())
                    .ok_or_else(|| eyre!("Missing copy ID"))?
                    .clone();
                set(&mut copy, "id", &id)?;
                set(&mut copy, "created", &Timestamp::now().as_millisecond())?;
                set(&mut copy, "version", &1)?;
                set(&mut copy, "versionNonce", &nonce())?;
                for key in [
                    "index",
                    "containerId",
                    "boundElements",
                    "frameId",
                    "groupIds",
                ] {
                    copy.remove(key);
                }
                item.copy_bindings(&mut copy, &duplicate_ids)?;
                translate(&mut copy, *delta)?;
                copies.push(copy);
                copy_ids.push(id);
                continue;
            }
            edit(fields, |fields| match action {
                CanvasAction::Move { delta } => {
                    if *delta != [0., 0.] {
                        item.detach(fields, |target| !selected.contains(target))?;
                    }
                    translate(fields, *delta)
                }
                CanvasAction::Delete => set(fields, "isDeleted", &true),
                CanvasAction::Resize { bounds } => {
                    validate_box(*bounds)?;
                    ensure!(!item.kind.is_path(), "Edit path points directly");
                    set(fields, "x", &bounds.x)?;
                    set(fields, "y", &bounds.y)?;
                    set(fields, "width", &bounds.width)?;
                    set(fields, "height", &bounds.height)?;
                    if item.kind == CanvasElementKind::Text {
                        set(fields, "autoResize", &false)?;
                    }
                    Ok(())
                }
                CanvasAction::SetPoint { index, at, bind } => {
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
                CanvasAction::SetText { text } => {
                    ensure!(
                        item.kind == CanvasElementKind::Text && item.reference.is_none(),
                        "Select editable text"
                    );
                    text_geometry(fields, text)
                }
                CanvasAction::Style {
                    stroke,
                    fill,
                    weight,
                    rounded,
                } => {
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
                    if let Some(on) = rounded {
                        rounding(fields, item.kind, *on)?;
                    }
                    Ok(())
                }
                _ => Err(eyre!("Unsupported selection edit")),
            })?;
        }
        ensure!(
            found == self.selection.len(),
            "Selection changed before the edit"
        );
        if !copies.is_empty() {
            scene.elements.extend(copies);
            self.selection = copy_ids;
        } else if matches!(action, CanvasAction::Delete) {
            self.selection.clear();
        }
        Ok(())
    }
}

fn validate_box(bounds: CanvasRect) -> Result<()> {
    bounds.validate()?;
    ensure!(
        bounds.width > 0. && bounds.height > 0.,
        "Shape must have positive dimensions"
    );
    Ok(())
}

fn nonce() -> u32 {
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

fn translate(fields: &mut SceneFields, delta: [f64; 2]) -> Result<()> {
    for (key, offset) in ["x", "y"].into_iter().zip(delta) {
        let value = number(fields, key).ok_or_else(|| eyre!("Missing {key}"))? + offset;
        ensure!(value.is_finite(), "Invalid translation");
        set(fields, key, &value)?;
    }
    Ok(())
}

fn text_geometry(fields: &mut SceneFields, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        bail!("Text cannot be empty");
    }
    let size = number(fields, "fontSize").unwrap_or(20.);
    let line_height = number(fields, "lineHeight").unwrap_or(1.25);
    if fields
        .get("autoResize")
        .is_none_or(|v| v.as_str() != "false")
    {
        let width = text.lines().map(|s| s.chars().count()).max().unwrap_or(1) as f64 * size * 0.56;
        set(fields, "width", &width)?;
        set(
            fields,
            "height",
            &(text.lines().count() as f64 * size * line_height),
        )?;
    }
    set(fields, "text", &text)?;
    set(fields, "originalText", &text)
}

fn rounding(fields: &mut SceneFields, kind: CanvasElementKind, on: bool) -> Result<()> {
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

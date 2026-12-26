use super::CanvasAction;
use super::CanvasAsset;
use super::CanvasAssets;
use super::CanvasDocument;
use super::CanvasGroupId;
use super::CanvasScene;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::CanvasViewport;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_document::nonce;
use super::canvas_document::translate;
use super::canvas_portable_json::CanvasPortableJson;
use super::canvas_publish::publish_output;
use super::canvas_publish::publish_when_ready;
use super::canvas_publish::stage_output;
use super::canvas_record::CanvasRecord;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFieldViews;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::custom_data;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::envelope_type;
use crate::interactive_scene_fields::file_map;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use teamy_cancellation::CancellationScope;
use uuid::Uuid;

const TYPE: &str = "excalidraw/clipboard";

/// A portable selection. Only visible members and their own image files can
/// cross this boundary. Internal copies share original bytes by digest.
#[derive(Debug, Clone, Facet, PartialEq)]
pub struct CanvasClipboard {
    scene: CanvasScene,
}

impl CanvasClipboard {
    fn empty() -> Result<Self> {
        let mut header = SceneFields::new();
        set(&mut header, "type", &TYPE)?;
        Ok(Self {
            scene: CanvasScene {
                header,
                elements: Vec::new(),
                files: BTreeMap::new(),
                had_files: true,
            },
        })
    }

    pub fn copy(doc: &CanvasDocument) -> Result<Self> {
        let selected = doc.selection.iter().collect::<HashSet<_>>();
        ensure!(!selected.is_empty(), "Select elements to copy");
        let mut clip = Self::empty()?;
        let mut ids = HashMap::new();
        for (fields, item) in doc
            .scene()
            .elements
            .iter()
            .filter(|f| !deleted(f))
            .zip(&doc.drawing().elements)
        {
            if !selected.contains(item.selection_id()) {
                continue;
            }
            ensure!(!item.locked, "Cannot copy a locked element");
            ids.insert(item.id.0.clone(), item.id.clone());
            if let Some(file_id) = &item.file_id
                && !clip.scene.files.contains_key(file_id)
            {
                let asset = doc
                    .scene()
                    .asset(file_id)
                    .ok_or_else(|| eyre!("Missing image data for {}", item.id.0))?;
                clip.scene.files.insert(file_id.clone(), asset.clone());
            }
            clip.scene.elements.push(fields.clone());
        }
        ensure!(
            selected.iter().all(|id| ids.contains_key(&id.0)),
            "Drawing selection changed before copying"
        );
        // Do not leak references to other elements in the source document.
        for fields in &mut clip.scene.elements {
            remap_links(fields, &ids)?;
        }
        Ok(clip)
    }

    /// Recognize only the formats handled by upstream clipboard.ts. Ordinary
    /// text (including unrelated JSON) remains available to the text tool.
    pub fn read(text: &str, assets: &CanvasAssets) -> Result<Option<Self>> {
        let text = text.trim_start_matches('\u{feff}').trim_start();
        if !text.starts_with('{') {
            return Ok(None);
        }
        let Ok(header) = facet_json::from_str_borrowed::<SceneFieldViews<'_>>(text) else {
            return Ok(None);
        };
        Self::from_header(header, &CanvasPortableJson::memory(text), assets, None)
    }

    fn from_header(
        mut header: SceneFieldViews<'_>,
        input: &CanvasPortableJson<'_>,
        assets: &CanvasAssets,
        scope: Option<&CancellationScope>,
    ) -> Result<Option<Self>> {
        if !matches!(
            envelope_type(&header).as_deref(),
            Some(TYPE | "excalidraw-api/clipboard" | "excalidraw")
        ) {
            return Ok(None);
        }
        let mut clip = Self::empty()?;
        let raw = header
            .remove("elements")
            .ok_or_else(|| eyre!("Clipboard scene is missing its elements"))?;
        clip.scene.elements =
            facet_json::from_str(raw.as_str()).wrap_err("Reading clipboard elements")?;
        drop(raw);
        clip.scene.elements.retain(|f| !deleted(f));
        ensure!(
            !clip.scene.elements.is_empty(),
            "No visible elements on the clipboard"
        );
        let mut records: SceneFieldViews<'_> = file_map(&header)
            .map(facet_json::from_str_borrowed)
            .transpose()?
            .unwrap_or_default();
        for fields in &clip.scene.elements {
            if let Some(scope) = scope {
                scope.bail_if_cancelled()?;
            }
            if let Some(id) = string(fields, "fileId")
                && !clip.scene.files.contains_key(&id)
            {
                let file = records
                    .remove(&id)
                    .ok_or_else(|| eyre!("Missing clipboard image {id}"))?;
                let metadata = facet_json::from_str_borrowed(file.as_str())
                    .wrap_err_with(|| format!("Reading metadata for clipboard image {id}"))?;
                let file = CanvasAsset::extract(metadata, input, assets, scope)
                    .wrap_err_with(|| format!("Importing clipboard image {id}"))?;
                clip.scene.files.insert(id, file);
            }
        }
        Ok(Some(clip))
    }

    pub fn write(&self, out: impl Write, assets: &CanvasAssets) -> Result<()> {
        self.scene.write_excalidraw(out, assets)
    }

    pub fn to_text(&self, assets: &CanvasAssets) -> Result<String> {
        self.scene.excalidraw_json(assets)
    }

    pub fn paste(self, doc: &CanvasDocument, at: [f64; 2]) -> Result<CanvasDocument> {
        let (scene, [cx, cy]) = CanvasDocument::fit_clipboard(self.scene)?;
        let mut next = doc.clone();
        next.insert_clip(Self { scene }, [at[0] - cx, at[1] - cy])?;
        Ok(next)
    }

    pub(super) fn append(self, target: &mut CanvasScene, delta: [f64; 2]) -> Result<()> {
        let mut ids = HashMap::new();
        for fields in &self.scene.elements {
            let id = string(fields, "id").ok_or_else(|| eyre!("An element is missing its ID"))?;
            ensure!(
                ids.insert(id, ExcalidrawElementId(fresh())).is_none(),
                "Duplicate element ID in selection"
            );
        }
        let mut images = HashMap::new();
        for (id, mut asset) in self.scene.files {
            if let Some(prior) = target.files.get(&id) {
                if *prior == asset {
                    continue;
                }
                // The sender can reuse local IDs for unrelated content.
                let next = fresh();
                asset.remap_id(&next)?;
                target.files.insert(next.clone(), asset);
                images.insert(id, next);
            } else {
                target.files.insert(id, asset);
            }
        }
        let mut groups = HashMap::new();
        let now = Timestamp::now().as_millisecond();
        for mut element in self.scene.elements {
            let source =
                string(&element, "id").ok_or_else(|| eyre!("Missing original element ID"))?;
            let id = ids
                .get(&source)
                .ok_or_else(|| eyre!("Missing target element ID"))?;
            let json_edge = remap_links(&mut element, &ids)?;
            let fields = element.make_mut();
            set(fields, "id", id)?;
            set(fields, "created", &now)?;
            set(fields, "updated", &now)?;
            set(fields, "version", &1)?;
            set(fields, "versionNonce", &nonce())?;
            fields.remove("index");
            let mut row = CanvasGroupId::read(fields)?;
            if !row.is_empty() {
                for old in &mut row {
                    *old = groups
                        .entry(old.clone())
                        .or_insert_with(CanvasGroupId::fresh)
                        .clone();
                }
                set(fields, "groupIds", &row)?;
            }
            if let Some(file) = string(fields, "fileId").and_then(|key| images.get(&key)) {
                set(fields, "fileId", file)?;
            }
            if json_edge && !target.header.contains_key("ctJsonCanvas") {
                set(&mut target.header, "ctJsonCanvas", &SceneFields::new())?;
            }
            translate(fields, delta)?;
            target.elements.push(element);
        }
        Ok(())
    }
}

fn fresh() -> String {
    Uuid::new_v4().simple().to_string()
}

/// Rewrite both directions of a relation. Opaque data on the links and the
/// elements stays intact. Never attach to a coincidentally identical ID in
/// the destination. A JSON Canvas edge needs both of its endpoint nodes.
/// Return whether this record carries a JSON Canvas edge.
fn remap_links(
    fields: &mut CanvasRecord,
    ids: &HashMap<String, ExcalidrawElementId>,
) -> Result<bool> {
    let id = string(fields, "id")
        .and_then(|s| ids.get(&s))
        .ok_or_else(|| eyre!("Missing element ID"))?;
    for key in ["containerId", "frameId"] {
        if let Some(parent) = string(fields, key) {
            let target = ids.get(&parent);
            if target.is_none_or(|to| to.0 != parent) {
                set(fields.make_mut(), key, &target.cloned())?;
            }
        }
    }
    for key in BINDING_KEYS {
        if let Some(raw) = non_null(fields, key) {
            let mut record: SceneFields = facet_json::from_str(raw)?;
            if let Some(old) = string(&record, "elementId")
                && let Some(target) = ids.get(&old)
            {
                if target.0 != old {
                    set(&mut record, "elementId", target)?;
                    set(fields.make_mut(), key, &record)?;
                }
            } else {
                set(fields.make_mut(), key, &Option::<u8>::None)?;
            }
        }
    }
    if let Some(raw) = non_null(fields, "boundElements") {
        let mut records = Vec::new();
        let mut changed = false;
        for mut entry in facet_json::from_str::<Vec<SceneFields>>(raw)? {
            if let Some(old) = string(&entry, "id")
                && let Some(member) = ids.get(&old)
            {
                if member.0 != old {
                    set(&mut entry, "id", member)?;
                    changed = true;
                }
                records.push(entry);
            } else {
                changed = true;
            }
        }
        if changed {
            set(fields.make_mut(), "boundElements", &records)?;
        }
    }
    if let Some(mut custom) = custom_data(fields)? {
        for key in ["ctJsonNode", "ctJsonEdge"] {
            if let Some(raw) = non_null(&custom, key) {
                let mut record: SceneFields = facet_json::from_str(raw)?;
                let mut changed = string(&record, "id").as_deref() != Some(&id.0);
                if key == "ctJsonEdge" {
                    for endpoint in ["fromNode", "toNode"] {
                        let old = string(&record, endpoint);
                        let node = old.as_ref().and_then(|s| ids.get(s)).ok_or_else(|| {
                            eyre!("Select both nodes when copying a JSON Canvas edge")
                        })?;
                        if old.as_deref() != Some(&node.0) {
                            set(&mut record, endpoint, node)?;
                            changed = true;
                        }
                    }
                }
                if changed {
                    set(&mut record, "id", id)?;
                    set(&mut custom, key, &record)?;
                    set(fields.make_mut(), "customData", &custom)?;
                }
            }
        }
        return Ok(non_null(&custom, "ctJsonEdge").is_some());
    }
    Ok(false)
}

impl CanvasStore {
    /// A cut is admitted only after the exact selection reaches its
    /// destination. A lost race with another editor leaves the source intact.
    pub fn copy_elements(
        &self,
        base: &CanvasSnapshot,
        cut: bool,
        deliver: impl FnOnce(&CanvasClipboard, &CanvasAssets) -> Result<()>,
    ) -> Result<CanvasSnapshot> {
        let clip = CanvasClipboard::copy(&base.document)?;
        self.deliver_selection(base, cut, None, || deliver(&clip, &self.assets()))
    }

    pub fn copy_elements_to(
        &self,
        base: &CanvasSnapshot,
        path: &Path,
        cut: bool,
        scope: &CancellationScope,
    ) -> Result<CanvasSnapshot> {
        ensure!(
            !path.try_exists()?,
            "Destination already exists. Choose a new file."
        );
        let clip = CanvasClipboard::copy(&base.document)?;
        let output = stage_output(path, |out| {
            clip.scene.write_portable(out, &self.assets(), Some(scope))
        })?;
        self.deliver_selection(base, cut, Some(scope), || publish_output(output, path))
    }

    fn deliver_selection(
        &self,
        base: &CanvasSnapshot,
        cut: bool,
        scope: Option<&CancellationScope>,
        deliver: impl FnOnce() -> Result<()>,
    ) -> Result<CanvasSnapshot> {
        let removed = cut
            .then(|| base.document.apply(&[CanvasAction::Delete]))
            .transpose()?;
        publish_when_ready(scope, "Publishing the canvas selection", || {
            deliver()?;
            match removed {
                Some(next) => self.commit(base, next, "Cut elements"),
                None => Ok(base.clone()),
            }
        })
    }

    pub fn paste_text(
        &self,
        base: &CanvasSnapshot,
        text: String,
        at: [f64; 2],
    ) -> Result<CanvasSnapshot> {
        CanvasViewport::validate_point(at)?;
        if let Some(clip) = CanvasClipboard::read(&text, &self.assets())? {
            self.commit(base, clip.paste(&base.document, at)?, "Paste elements")
        } else {
            self.apply(base, &[CanvasAction::Text { at, text }])
        }
    }

    pub fn paste_elements(
        &self,
        base: &CanvasSnapshot,
        text: &str,
        at: [f64; 2],
        scope: &CancellationScope,
    ) -> Result<CanvasSnapshot> {
        CanvasViewport::validate_point(at)?;
        self.paste_portable(base, &CanvasPortableJson::memory(text), at, scope)
    }

    pub fn paste_elements_from_file(
        &self,
        base: &CanvasSnapshot,
        path: &Path,
        at: [f64; 2],
        scope: &CancellationScope,
    ) -> Result<CanvasSnapshot> {
        CanvasViewport::validate_point(at)?;
        let input = CanvasPortableJson::open(path, Some(scope))
            .wrap_err_with(|| format!("Reading {}", path.display()))?;
        scope.bail_if_cancelled()?;
        self.paste_portable(base, &input, at, scope)
    }

    fn paste_portable(
        &self,
        base: &CanvasSnapshot,
        input: &CanvasPortableJson<'_>,
        at: [f64; 2],
        scope: &CancellationScope,
    ) -> Result<CanvasSnapshot> {
        // The CLI explicitly named a selection file. Keep the parser's
        // diagnostics, unlike the editor's ordinary text fallback.
        let header = facet_json::from_str_borrowed(input.as_str().trim_start_matches('\u{feff}'))
            .wrap_err("Parsing the selection file")?;
        let clip = CanvasClipboard::from_header(header, input, &self.assets(), Some(scope))?
            .ok_or_else(|| eyre!("Expected Excalidraw clipboard data or an Excalidraw scene"))?;
        let next = clip.paste(&base.document, at)?;
        scope.with_deferral("Pasting canvas elements", |_| {
            self.commit(base, next, "Paste elements")
        })
    }
}

cloud_terrastodon_registry::register_thing!(CanvasClipboard);

#[cfg(test)]
#[path = "canvas_clipboard_tests.rs"]
mod canvas_clipboard_tests;

use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasGroupId;
use super::CanvasPathEnd;
use super::CanvasRect;
use super::CanvasScene;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_element_cache::CanvasElementCache;
use super::canvas_rgba;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::string;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashSet;

/// A scene's visible content in paint order, without encoded image bytes.
/// Only changed scenes are projected. Panning, zooming and selecting use
/// these prepared values directly.
#[derive(Debug, Clone, Facet, PartialEq)]
pub struct CanvasDrawing {
    pub elements: Vec<CanvasElement>,
    pub background: String,
    pub warnings: Vec<String>,
}

impl CanvasDrawing {
    pub fn read(scene: &CanvasScene) -> Result<Self> {
        Self::project(scene, &CanvasElementCache::default())
    }

    pub(super) fn project(scene: &CanvasScene, cache: &CanvasElementCache<'_>) -> Result<Self> {
        let mut warnings = Vec::new();
        let mut elements = Vec::new();
        let mut ids = HashSet::new();
        for fields in scene.elements.iter().filter(|f| !deleted(f)) {
            let mut item = cache.project(fields)?;
            let id = &item.id.0;
            ensure!(ids.insert(id.clone()), "Repeated visible element ID {id}");
            // Reused group membership was validated against the same
            // groupIds field. Fresh and malformed records start empty,
            // so unreadable groups still lock the item and warn on edits.
            if item.group_ids.is_empty() {
                match CanvasGroupId::read(fields) {
                    Ok(groups) => item.group_ids = groups,
                    Err(error) => {
                        item.locked = true;
                        warnings.push(format!("Element {id} has unreadable groupIds and is locked. Its original data is retained. {error:#}"));
                    }
                }
            }
            if item.kind == CanvasElementKind::Unknown {
                let name = string(fields, "type").unwrap_or_default();
                warnings.push(format!(
                    "{name} {id} is shown as a placeholder. Its original data is retained."
                ));
            }
            if item.kind == CanvasElementKind::Image
                && item
                    .file_id
                    .as_deref()
                    .and_then(|f| scene.asset(f))
                    .and_then(|a| a.digest())
                    .is_none()
            {
                warnings.push(format!(
                    "Image {id} has no supported local image data. The original record is retained."
                ));
            }
            if item.can_style_stroke() && item.stroke_style.is_none() {
                let issue = if non_null(fields, "strokeStyle")
                    .is_some_and(|raw| raw.trim_start().starts_with('"'))
                {
                    "an unrecognized"
                } else {
                    "a malformed"
                };
                warnings.push(format!(
                    "Element {id} has {issue} strokeStyle. CT shows a solid stroke and kept the original field."
                ));
            }
            if item.kind == CanvasElementKind::Arrow {
                for end in [CanvasPathEnd::Start, CanvasPathEnd::End] {
                    if end.unrecognized(&item, fields) {
                        let key = end.key();
                        warnings.push(format!(
                            "Arrow {id} has an unrecognized {key}. CT hid the marker and kept its original data."
                        ));
                    }
                }
                for (key, binding) in BINDING_KEYS.into_iter().zip(&item.bindings) {
                    if binding.is_none() && non_null(fields, key).is_some() {
                        warnings.push(format!(
                            "Arrow {id} has an unrecognized {key}. CT left that end free and retained the original field."
                        ));
                    }
                }
            }
            elements.push(item);
        }
        let background = non_null(&scene.header, "appState")
            .and_then(|value| {
                let Ok(state) = facet_json::from_str::<SceneFields>(value) else {
                    warnings.push("Unrecognized appState. CT kept the original value and used a white background.".into());
                    return None;
                };
                non_null(&state, "viewBackgroundColor")?;
                let color = string(&state, "viewBackgroundColor")
                    .filter(|value| canvas_rgba(value).is_some());
                if color.is_none() {
                    warnings.push("Unsupported viewBackgroundColor. CT kept the original value and used a white background.".into());
                }
                color
            }).unwrap_or_else(|| "#ffffff".into());
        let mut drawing = Self {
            elements,
            background,
            warnings,
        };
        drawing.resolve_json_routes()?;
        drawing.resolve_labels();
        Ok(drawing)
    }

    pub fn bounds(&self) -> Option<CanvasRect> {
        self.elements
            .iter()
            .map(CanvasElement::visible_bounds)
            .reduce(CanvasRect::union)
    }

    /// Expand a normalized owner selection just as a click or marquee does.
    /// A bound label never becomes an independent selection target.
    pub fn include_groups(&self, owners: &mut Vec<ExcalidrawElementId>) {
        if owners.is_empty() {
            return;
        }
        let mut chosen = owners.iter().collect::<HashSet<_>>();
        let groups = self
            .elements
            .iter()
            .filter(|item| chosen.contains(&item.id))
            .filter_map(|item| item.group_ids.last())
            .collect::<HashSet<_>>();
        if groups.is_empty() {
            return;
        }
        let mut extra = Vec::new();
        for item in &self.elements {
            if !item.locked
                && item.label.is_none()
                && item.group_ids.last().is_some_and(|id| groups.contains(id))
                && chosen.insert(&item.id)
            {
                extra.push(item.id.clone());
            }
        }
        owners.extend(extra);
    }

    /// Keep paint order and include a selected owner's attached text. An
    /// explicit empty selection paints nothing, even if the viewport is full.
    pub fn elements_for<'a>(
        &'a self,
        selection: Option<&'a [ExcalidrawElementId]>,
    ) -> impl Iterator<Item = &'a CanvasElement> {
        let owners = selection.map(|ids| ids.iter().collect::<HashSet<_>>());
        self.elements.iter().filter(move |item| {
            owners
                .as_ref()
                .is_none_or(|set| set.contains(item.selection_id()))
        })
    }

    pub fn selected_bounds(&self, ids: &[ExcalidrawElementId]) -> Option<CanvasRect> {
        if ids.is_empty() {
            return None;
        }
        self.elements_for(Some(ids))
            .map(CanvasElement::visible_bounds)
            .reduce(CanvasRect::union)
    }

    pub fn element(&self, id: &ExcalidrawElementId) -> Option<&CanvasElement> {
        self.elements.iter().find(|e| e.id == *id)
    }

    pub fn hit(&self, point: [f64; 2], zoom: f64) -> Option<&CanvasElement> {
        self.elements.iter().rev().find_map(|e| {
            if e.locked
                || !e.visible_bounds().expand(5. / zoom).contains(point)
                || !e.hit(point, 5. / zoom)
            {
                return None;
            }
            if let Some(label) = &e.label {
                self.element(&label.container_id)
                    .filter(|target| !target.locked)
            } else {
                Some(e)
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(CanvasDrawing);

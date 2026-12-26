use super::CanvasBinding;
use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasGroupId;
use super::CanvasPathEnd;
use super::CanvasScene;
use super::JsonCanvasEdge;
use super::JsonCanvasEnd;
use super::JsonCanvasNode;
use super::JsonCanvasSide;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_document::path_geometry;
use super::canvas_element_cache::CanvasElementCache;
use super::canvas_rgba;
use super::json_canvas_companions::JsonCanvasCompanions;
use crate::ExcalidrawStrokeStyle;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::custom_data;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::HashMap;
use std::collections::HashSet;

/// The [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/) interchange model.
/// The typed projection validates references. Original records travel alongside
/// their corresponding shapes, so extensions survive native editing.
#[derive(Debug, Clone, Facet, PartialEq)]
pub struct JsonCanvas {
    #[facet(default)]
    pub nodes: Vec<JsonCanvasNode>,
    #[facet(default)]
    pub edges: Vec<JsonCanvasEdge>,
}

impl JsonCanvas {
    pub fn import(json: &str) -> Result<CanvasScene> {
        Self::read(json, None)
    }

    pub(super) fn read(
        json: &str,
        mut companions: Option<&mut JsonCanvasCompanions<'_>>,
    ) -> Result<CanvasScene> {
        let json = json.trim_start_matches('\u{feff}');
        let model: Self = facet_json::from_str(json).wrap_err("Reading JSON Canvas 1.0")?;
        let mut header: SceneFields = facet_json::from_str(json)?;
        let nodes = records(&mut header, "nodes")?;
        let edges = records(&mut header, "edges")?;
        let mut scene = CanvasScene::blank()?;
        set(&mut scene.header, "ctJsonCanvas", &header)?;
        let mut seen = HashSet::new();
        let mut bounds = HashMap::new();
        for (node, raw) in model.nodes.iter().zip(nodes) {
            ensure!(seen.insert(&node.id), "Duplicate node ID {}", node.id.0);
            node.validate()?;
            bounds.insert(node.id.clone(), node.bounds());
            let image = match &mut companions {
                Some(assets) => assets.image(node, &mut scene)?,
                None => None,
            };
            scene.elements.push(node.record(&raw, image)?.into());
        }
        for (edge, raw) in model.edges.iter().zip(edges) {
            ensure!(
                !edge.id.0.is_empty() && seen.insert(&edge.id),
                "Empty or duplicate edge ID {}",
                edge.id.0
            );
            scene.elements.push(edge.record(&raw, &bounds)?.into());
        }
        Ok(scene)
    }

    /// Recompute imported edge anchors after a node moves. Removing an
    /// endpoint also removes its edges as part of the same undoable edit.
    pub(super) fn reattach(
        scene: &mut CanvasScene,
        before: &super::CanvasDrawing,
        cache: &CanvasElementCache<'_>,
    ) -> Result<()> {
        // External editors can keep customData and drop top-level extensions.
        if !before.elements.iter().any(|e| e.json_edge) {
            return Ok(());
        }
        let mut nodes = HashMap::new();
        for fields in scene.elements.iter().filter(|f| !deleted(f)) {
            let parsed;
            let item = if let Some(cached) = cache.get(fields) {
                cached
            } else {
                parsed = CanvasElement::read(fields)?;
                &parsed
            };
            if !item.kind.is_path() {
                nodes.insert(item.id.clone(), item.bounds);
            }
        }
        for fields in scene.elements.iter_mut().filter(|f| !deleted(f)) {
            let data = custom_data(fields)?.unwrap_or_default();
            let Some(raw) = non_null(&data, "ctJsonEdge") else {
                continue;
            };
            let edge: JsonCanvasEdge = facet_json::from_str(raw)?;
            let mut points = CanvasElement::read(fields)?.points;
            ensure!(points.len() >= 2, "Invalid JSON Canvas edge {}", edge.id.0);
            if !nodes.contains_key(&edge.from_node) || !nodes.contains_key(&edge.to_node) {
                fields.edit(|fields| set(fields, "isDeleted", &true))?;
                continue;
            }
            let anchors = edge.points(&nodes)?;
            if points.first() == anchors.first() && points.last() == anchors.last() {
                continue;
            }
            if points.len() == 2 || points.first() == points.last() {
                points = anchors;
            } else if let (Some(start), Some(end)) = (anchors.first(), anchors.last()) {
                points[0] = *start;
                if let Some(last) = points.last_mut() {
                    *last = *end;
                }
            }
            fields.edit(|fields| path_geometry(fields, &points))?;
        }
        Ok(())
    }

    /// Keep visible text and the interchange record in sync. An editable
    /// export must not keep stale wording in the custom data of a live card.
    pub(super) fn set_content(
        fields: &mut SceneFields,
        item: &CanvasElement,
        text: &str,
    ) -> Result<()> {
        let key = if item.json_edge {
            "ctJsonEdge"
        } else {
            "ctJsonNode"
        };
        let mut data = custom_data(fields)?.ok_or_else(|| eyre!("Missing JSON Canvas metadata"))?;
        let record = data
            .get(key)
            .ok_or_else(|| eyre!("Missing JSON Canvas record"))?;
        let mut original: SceneFields = facet_json::from_str(record.as_str())?;
        if item.has_json_caption() {
            if text.is_empty() {
                original.remove("label");
            } else {
                set(&mut original, "label", &text)?;
            }
            set(&mut data, "ctCaption", &text)?;
        } else {
            JsonCanvasNode::write_text(&mut original, item, text, true)?;
            set(fields, "text", &text)?;
            set(fields, "originalText", &text)?;
        }
        set(&mut data, key, &original)?;
        set(fields, "customData", &data)
    }

    /// Preserve a native JSON Canvas's extensions. Approximate other shapes
    /// only on explicit opt-in. Image file paths must refer to bytes the
    /// caller publishes adjacent to the .canvas file.
    pub fn export(
        document: &CanvasDocument,
        images: &HashMap<String, String>,
        allow_lossy: bool,
    ) -> Result<String> {
        let scene = document.scene();
        let mut root: SceneFields = non_null(&scene.header, "ctJsonCanvas")
            .map(facet_json::from_str)
            .transpose()?
            .unwrap_or_default();
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let mut shape_bounds = HashMap::new();
        let labels = document
            .drawing()
            .elements
            .iter()
            .filter_map(|e| {
                e.label
                    .as_ref()
                    .map(|label| (&label.container_id, label.original.as_str()))
            })
            .collect::<HashMap<_, _>>();
        ensure!(
            allow_lossy || labels.is_empty(),
            "JSON Canvas maps bound text to node and edge labels. Allow lossy export or use .excalidraw."
        );
        let mut saw_edge = false;
        for (fields, item) in scene
            .elements
            .iter()
            .filter(|e| !deleted(e))
            .zip(&document.drawing().elements)
        {
            ensure!(
                allow_lossy || CanvasGroupId::read(fields)?.is_empty(),
                "JSON Canvas cannot retain Excalidraw groups. Allow lossy export or use .excalidraw."
            );
            ensure!(
                allow_lossy
                    || (item.angle == 0.
                        && item.fill == "transparent"
                        && item.opacity == 1.
                        && item.weight == 2.
                        && item.stroke_style == Some(ExcalidrawStrokeStyle::Solid)
                        && !item.rounded
                        && item.stroke != "transparent"),
                "JSON Canvas cannot represent this rotation, opacity or style. Allow lossy export or use .excalidraw."
            );
            if item.kind.is_path() || item.label.is_some() {
                saw_edge |= item.kind.is_path();
                continue;
            }
            ensure!(
                allow_lossy || !saw_edge,
                "JSON Canvas stores edges separately from nodes and cannot keep an edge behind a node. Allow lossy export or use .excalidraw."
            );
            let data = custom_data(fields)?.unwrap_or_default();
            let original = non_null(&data, "ctJsonNode")
                .map(facet_json::from_str::<SceneFields>)
                .transpose()?;
            ensure!(
                allow_lossy || original.is_some(),
                "Converting Excalidraw shapes to JSON Canvas loses styling, bindings and some geometry. Explicitly allow lossy export or use .excalidraw."
            );
            let mut node = original.unwrap_or_default();
            if node.is_empty() {
                match item.kind {
                    CanvasElementKind::Text => {
                        set(&mut node, "type", &"text")?;
                        if item.resource_address().is_some() {
                            set(&mut node, JsonCanvasNode::RESOURCE_MARKER, &true)?;
                        }
                    }
                    CanvasElementKind::Image => set(&mut node, "type", &"file")?,
                    _ => set(&mut node, "type", &"group")?,
                }
            }
            if item.kind == CanvasElementKind::Image {
                ensure!(
                    string(&node, "type").as_deref() == Some("file"),
                    "Image {} has inconsistent JSON Canvas metadata",
                    item.id.0
                );
                ensure!(
                    allow_lossy || item.uv == [[0., 0.], [1., 1.]],
                    "JSON Canvas cannot represent image cropping or flips. Allow lossy export or use .excalidraw."
                );
                let path = item
                    .file_id
                    .as_ref()
                    .and_then(|id| images.get(id))
                    .ok_or_else(|| eyre!("Missing portable image for {}", item.id.0))?;
                set(&mut node, "file", path)?;
            }
            set(&mut node, "id", &item.id)?;
            if let Some(label) = labels.get(&item.id) {
                set(&mut node, "label", label)?;
            }
            if string(&node, "type").as_deref() == Some("text") {
                let text = item
                    .resource_address()
                    .or(item.text.as_deref())
                    .unwrap_or_default();
                JsonCanvasNode::write_text(&mut node, item, text, allow_lossy)?;
            }
            let b = item.bounds;
            for (name, n) in [
                ("x", b.x),
                ("y", b.y),
                ("width", b.width),
                ("height", b.height),
            ] {
                ensure!(
                    allow_lossy || n.fract() == 0.,
                    "Fractional coordinates need rounding for JSON Canvas. Allow lossy export to continue."
                );
                let value = integer_coordinate(n)?;
                ensure!(
                    allow_lossy || !matches!(name, "width" | "height") || value > 0,
                    "JSON Canvas requires positive node dimensions. Allow lossy export to set a minimum size of one."
                );
                set(
                    &mut node,
                    name,
                    &if matches!(name, "width" | "height") {
                        value.max(1)
                    } else {
                        value
                    },
                )?;
            }
            update_color(&mut node, item, allow_lossy)?;
            shape_bounds.insert(item.id.clone(), item.bounds);
            nodes.push(node);
        }
        for (fields, item) in scene
            .elements
            .iter()
            .filter(|e| !deleted(e))
            .zip(&document.drawing().elements)
        {
            if !item.kind.is_path() {
                continue;
            }
            let data = custom_data(fields)?.unwrap_or_default();
            if let Some(raw) = non_null(&data, "ctJsonEdge") {
                let original: JsonCanvasEdge = facet_json::from_str(raw)?;
                let mut edge: SceneFields = facet_json::from_str(raw)?;
                ensure!(
                    allow_lossy || item.points == original.points(&shape_bounds)?,
                    "JSON Canvas will reroute edited paths. Allow lossy export to continue."
                );
                for (at, key, previous) in [
                    (
                        CanvasPathEnd::Start,
                        "fromEnd",
                        original.from_end.unwrap_or(JsonCanvasEnd::None),
                    ),
                    (
                        CanvasPathEnd::End,
                        "toEnd",
                        original.to_end.unwrap_or(JsonCanvasEnd::Arrow),
                    ),
                ] {
                    let current = JsonCanvasEnd::from_marker(at, item, fields, allow_lossy)?;
                    // Keep omitted defaults and opaque fields from the imported edge.
                    if previous != current {
                        set(&mut edge, key, &current)?;
                    }
                }
                update_color(&mut edge, item, allow_lossy)?;
                set(&mut edge, "id", &item.id)?;
                edges.push(edge);
                continue;
            }
            ensure!(
                allow_lossy,
                "Free paths need endpoints and rerouting for JSON Canvas. Allow lossy export or use .excalidraw."
            );
            let mut edge = SceneFields::new();
            set(&mut edge, "id", &item.id)?;
            if let Some(label) = labels.get(&item.id) {
                set(&mut edge, "label", label)?;
            }
            for (index, (key, side, point)) in [
                ("fromNode", "fromSide", item.points.first()),
                ("toNode", "toSide", item.points.last()),
            ]
            .into_iter()
            .enumerate()
            {
                let point = point.copied().ok_or_else(|| eyre!("Path has no points"))?;
                let binding = if item.kind == CanvasElementKind::Arrow {
                    item.bindings[index].clone()
                } else {
                    // Legacy lines can carry a target even though only
                    // arrows participate in interactive snapping.
                    CanvasBinding::read(fields, BINDING_KEYS[index])
                };
                let bound = binding
                    .map(|binding| binding.element_id)
                    .filter(|id| shape_bounds.contains_key(id));
                let near = document.drawing().elements.iter().rev().find(|e| {
                    shape_bounds.contains_key(&e.id) && e.bounds.expand(12.).contains(point)
                });
                if let Some(id) = bound.or_else(|| near.map(|e| e.id.clone())) {
                    set(&mut edge, key, &id)?;
                    set(
                        &mut edge,
                        side,
                        &JsonCanvasSide::facing(shape_bounds[&id], point),
                    )?;
                } else {
                    // A free endpoint has no JSON Canvas counterpart.
                    let id = uuid::Uuid::new_v4().simple().to_string();
                    let mut anchor = SceneFields::new();
                    set(&mut anchor, "id", &id)?;
                    set(&mut anchor, "type", &"text")?;
                    set(&mut anchor, "text", &"")?;
                    set(&mut anchor, "x", &integer_coordinate(point[0])?)?;
                    set(&mut anchor, "y", &integer_coordinate(point[1])?)?;
                    set(&mut anchor, "width", &1)?;
                    set(&mut anchor, "height", &1)?;
                    nodes.push(anchor);
                    set(&mut edge, key, &id)?;
                }
            }
            for (at, key) in [
                (CanvasPathEnd::Start, "fromEnd"),
                (CanvasPathEnd::End, "toEnd"),
            ] {
                let value = JsonCanvasEnd::from_marker(at, item, fields, allow_lossy)?;
                set(&mut edge, key, &value)?;
            }
            update_color(&mut edge, item, allow_lossy)?;
            edges.push(edge);
        }
        set(&mut root, "nodes", &nodes)?;
        set(&mut root, "edges", &edges)?;
        let output = facet_json::to_string(&root)?;
        Self::import(&output).wrap_err("Verifying exported JSON Canvas references")?;
        Ok(output)
    }
}

fn integer_coordinate(value: f64) -> Result<i64> {
    ensure!(value.is_finite(), "JSON Canvas coordinates must be finite");
    i64::try_from(value.round() as i128)
        .wrap_err("Coordinate is outside the signed 64-bit JSON Canvas range")
}

fn update_color(record: &mut SceneFields, item: &CanvasElement, allow_lossy: bool) -> Result<()> {
    let color = string(record, "color");
    if color.as_deref().map(canvas_color).unwrap_or("#1e1e1e") == item.stroke {
        // Preserve unchanged presets and extension values verbatim.
        return Ok(());
    }
    let rgba = canvas_rgba(&item.stroke);
    ensure!(
        allow_lossy || matches!(rgba, Some([_, _, _, 255])),
        "JSON Canvas requires an opaque RGB color. Allow lossy export or use .excalidraw."
    );
    if let Some([r, g, b, alpha]) = rgba
        && alpha != 0
    {
        set(record, "color", &format!("#{r:02x}{g:02x}{b:02x}"))?;
    } else {
        record.remove("color");
    }
    Ok(())
}

fn records(header: &mut SceneFields, key: &str) -> Result<Vec<SceneFields>> {
    Ok(header
        .remove(key)
        .map(|v| facet_json::from_str(v.as_str()))
        .transpose()?
        .unwrap_or_default())
}

pub(super) fn canvas_color(value: &str) -> &str {
    match value {
        "1" => "#e03131",
        "2" => "#f08c00",
        "3" => "#e5b500",
        "4" => "#2f9e44",
        "5" => "#1098ad",
        "6" => "#7048e8",
        _ => value,
    }
}

cloud_terrastodon_registry::register_thing!(JsonCanvas);
#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasAction;
    use crate::CanvasStore;
    use crate::ExcalidrawArrowhead;

    const SAMPLE: &str = include_str!("../../tests/fixtures/jsoncanvas/sample.canvas");

    #[test]
    fn node_order_survives_but_edges_behind_nodes_need_loss_consent() -> Result<()> {
        use crate::CanvasLayerMove;

        let mut source: JsonCanvas = facet_json::from_str(SAMPLE)?;
        let doc = CanvasDocument::open(JsonCanvas::import(SAMPLE)?)?;
        let reordered = doc.apply(&[
            CanvasAction::Select {
                ids: vec![source.nodes[1].id.clone()],
            },
            CanvasAction::Layer {
                direction: CanvasLayerMove::Backward,
            },
        ])?;
        source.nodes.swap(0, 1);
        let wire = JsonCanvas::export(&reordered, &HashMap::new(), false)?;
        let round_trip: JsonCanvas = facet_json::from_str(&wire)?;
        assert_eq!(round_trip, source);

        let behind = reordered.apply(&[
            CanvasAction::Select {
                ids: vec![source.edges[0].id.clone()],
            },
            CanvasAction::Layer {
                direction: CanvasLayerMove::Back,
            },
        ])?;
        assert_eq!(behind.drawing().elements[0].id, source.edges[0].id);
        let error = JsonCanvas::export(&behind, &HashMap::new(), false).unwrap_err();
        assert!(error.to_string().contains("edge behind a node"));
        let accepted = JsonCanvas::export(&behind, &HashMap::new(), true)?;
        assert_eq!(facet_json::from_str::<JsonCanvas>(&accepted)?, source);
        Ok(())
    }

    #[test]
    fn edited_markers_round_trip_and_special_shapes_need_loss_consent() -> Result<()> {
        let source: JsonCanvas = facet_json::from_str(SAMPLE)?;
        let doc = CanvasDocument::open(JsonCanvas::import(SAMPLE)?)?;
        let edited = doc.apply(&[
            CanvasAction::Select {
                ids: vec![source.edges[0].id.clone()],
            },
            CanvasAction::Arrowhead {
                at: CanvasPathEnd::Start,
                shape: Some(ExcalidrawArrowhead::Arrow),
            },
            CanvasAction::Arrowhead {
                at: CanvasPathEnd::End,
                shape: None,
            },
        ])?;
        let output = JsonCanvas::export(&edited, &HashMap::new(), false)?;
        let reopened = CanvasDocument::open(JsonCanvas::import(&output)?)?;
        let edge = reopened.drawing().element(&source.edges[0].id).unwrap();
        assert_eq!(edge.start_arrowhead, Some(ExcalidrawArrowhead::Arrow));
        assert!(edge.end_arrowhead.is_none());
        let specialized = edited.apply(&[CanvasAction::Arrowhead {
            at: CanvasPathEnd::End,
            shape: Some(ExcalidrawArrowhead::CardinalityZeroOrMany),
        }])?;
        assert!(JsonCanvas::export(&specialized, &HashMap::new(), false).is_err());
        let rounded = JsonCanvas::export(&specialized, &HashMap::new(), true)?;
        let restored = CanvasDocument::open(JsonCanvas::import(&rounded)?)?;
        assert_eq!(
            restored
                .drawing()
                .element(&source.edges[0].id)
                .unwrap()
                .end_arrowhead,
            Some(ExcalidrawArrowhead::Arrow)
        );
        assert_eq!(
            specialized.selected().unwrap().end_arrowhead,
            Some(ExcalidrawArrowhead::CardinalityZeroOrMany)
        );
        Ok(())
    }

    #[test]
    fn official_sample_survives_native_and_excalidraw_round_trips() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let assets = CanvasStore::new(dir.path().to_owned()).assets();
        let expected: JsonCanvas = facet_json::from_str(SAMPLE)?;
        let mut input: SceneFields = facet_json::from_str(SAMPLE)?;
        set(&mut input, "vendor", &u64::MAX)?;
        let scene = JsonCanvas::import(&facet_json::to_string(&input)?)?;
        let excalidraw = scene.excalidraw_json(&assets)?;
        let doc = CanvasDocument::open(CanvasScene::import_excalidraw(&excalidraw, &assets)?)?;
        let result = JsonCanvas::export(&doc, &HashMap::new(), false)?;
        assert!(result.contains(&u64::MAX.to_string()));
        let roundtrip: JsonCanvas = facet_json::from_str(&result)?;
        assert_eq!(roundtrip, expected);
        let edge = &expected.edges[0];
        let before = doc.drawing().element(&edge.id).unwrap().points[0];
        let moved = doc.apply(&[
            CanvasAction::Select {
                ids: vec![edge.from_node.clone()],
            },
            CanvasAction::Move { delta: [12., -20.] },
        ])?;
        assert_eq!(
            moved.drawing().element(&edge.id).unwrap().points[0],
            [before[0] + 12., before[1] - 20.]
        );
        let deleted = moved.apply(&[CanvasAction::Delete])?;
        let remaining: JsonCanvas =
            facet_json::from_str(&JsonCanvas::export(&deleted, &HashMap::new(), false)?)?;
        assert!(remaining.edges.is_empty());
        Ok(())
    }

    #[test]
    fn external_stroke_edits_keep_opaque_colors_and_require_consent_for_color_loss() -> Result<()> {
        let mut input: JsonCanvas = facet_json::from_str(SAMPLE)?;
        input.nodes[0].color = Some("vendor-color".into());
        let mut scene = JsonCanvas::import(&facet_json::to_string(&input)?)?;
        let edge = input.nodes.len();
        set(scene.elements[edge].make_mut(), "strokeColor", &"#a5c")?;
        let export = |scene: &CanvasScene, lossy| -> Result<JsonCanvas> {
            let document = CanvasDocument::open(scene.clone())?;
            let json = JsonCanvas::export(&document, &HashMap::new(), lossy)?;
            Ok(facet_json::from_str(&json)?)
        };
        for pattern in ["dashed", "dotted", "futureStroke"] {
            let mut decorated = scene.clone();
            set(decorated.elements[edge].make_mut(), "strokeStyle", &pattern)?;
            assert!(
                export(&decorated, false)
                    .unwrap_err()
                    .to_string()
                    .contains("style")
            );
            assert_eq!(export(&decorated, true)?.edges[0].id, input.edges[0].id);
        }
        let changed = export(&scene, false)?;
        assert_eq!(changed.nodes[0].color, input.nodes[0].color);
        assert_eq!(changed.edges[0].color.as_deref(), Some("#aa55cc"));
        set(scene.elements[0].make_mut(), "strokeColor", &"red")?;
        assert_eq!(
            export(&scene, false)?.nodes[0].color.as_deref(),
            Some("#ff0000")
        );
        set(scene.elements[edge].make_mut(), "strokeColor", &"#12345680")?;
        assert!(
            export(&scene, false)
                .unwrap_err()
                .to_string()
                .contains("opaque RGB")
        );
        assert_eq!(
            export(&scene, true)?.edges[0].color.as_deref(),
            Some("#123456")
        );
        set(scene.elements[edge].make_mut(), "strokeColor", &"unknown")?;
        assert!(export(&scene, false).is_err());
        assert!(export(&scene, true)?.edges[0].color.is_none());
        Ok(())
    }

    #[test]
    fn changed_color_survives_but_edited_geometry_or_fill_requires_consent() -> Result<()> {
        let doc = CanvasDocument::open(JsonCanvas::import(SAMPLE)?)?;
        let sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
        let colored = doc.apply(&[
            CanvasAction::Select {
                ids: vec![sample.edges[0].id.clone()],
            },
            CanvasAction::Style {
                stroke: Some("#123456".into()),
                fill: None,
                weight: None,
                pattern: None,
                rounded: None,
                opacity: None,
            },
        ])?;
        let updated: JsonCanvas =
            facet_json::from_str(&JsonCanvas::export(&colored, &HashMap::new(), false)?)?;
        assert_eq!(updated.edges[0].color.as_deref(), Some("#123456"));
        for action in [
            CanvasAction::Style {
                stroke: None,
                fill: Some("#abcdef".into()),
                weight: None,
                pattern: None,
                rounded: None,
                opacity: None,
            },
            CanvasAction::SetPoint {
                index: 0,
                at: [1., 2.],
                bind: false,
            },
        ] {
            let changed = colored.apply(&[action])?;
            assert!(JsonCanvas::export(&changed, &HashMap::new(), false).is_err());
            JsonCanvas::export(&changed, &HashMap::new(), true)?;
        }
        Ok(())
    }

    #[test]
    fn converting_a_free_arrow_preserves_marker_presence_only_with_consent() -> Result<()> {
        let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points: vec![[0., 0.], [200., 0.]],
                curved: false,
                bind: false,
            },
            CanvasAction::Arrowhead {
                at: CanvasPathEnd::End,
                shape: Some(ExcalidrawArrowhead::Diamond),
            },
        ])?;
        let mut scene = doc.scene().clone();
        set(
            scene.elements[0].make_mut(),
            "startArrowhead",
            &"unfamiliar_marker",
        )?;
        let doc = CanvasDocument::open(scene)?;
        assert!(JsonCanvas::export(&doc, &HashMap::new(), false).is_err());
        let wire = JsonCanvas::export(&doc, &HashMap::new(), true)?;
        let converted: JsonCanvas = facet_json::from_str(&wire)?;
        assert_eq!(converted.edges[0].to_end, Some(JsonCanvasEnd::Arrow));
        assert_eq!(converted.edges[0].from_end, Some(JsonCanvasEnd::Arrow));
        assert_eq!(
            string(&doc.scene().elements[0], "startArrowhead").as_deref(),
            Some("unfamiliar_marker")
        );
        Ok(())
    }

    #[test]
    fn unsupported_conversion_requires_opt_in_and_keeps_free_endpoints() -> Result<()> {
        let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[0., 0.], [10., 50.], [200., 200.]],
            curved: true,
            bind: false,
        }])?;
        assert!(JsonCanvas::export(&doc, &HashMap::new(), false).is_err());
        let exported = JsonCanvas::export(&doc, &HashMap::new(), true)?;
        let projected: JsonCanvas = facet_json::from_str(&exported)?;
        assert_eq!(projected.nodes.len(), 2);
        assert_eq!(projected.edges.len(), 1);
        let mut invalid = projected;
        invalid.nodes.clear();
        assert!(JsonCanvas::import(&facet_json::to_string(&invalid)?).is_err());
        Ok(())
    }
}

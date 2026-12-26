use super::CanvasAction;
use super::CanvasCardKind;
use super::CanvasDocument;
use super::CanvasStore;
use super::JsonCanvas;
use crate::CanvasExportOptions;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use eyre::Result;
use std::collections::HashMap;
use std::fs;
use teamy_cancellation::CancellationToken;

const SAMPLE: &str = include_str!("../../tests/fixtures/jsoncanvas/sample.canvas");

#[test]
fn integer_boxes_do_not_silently_round_or_collapse_on_import() -> Result<()> {
    let mut sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
    for (x, width) in [
        (9_007_199_254_740_993, 320),
        (9_007_199_254_740_992, 1),
        (i64::MAX, 400),
    ] {
        sample.nodes[0].x = x;
        sample.nodes[0].width = width;
        let error = JsonCanvas::import(&facet_json::to_string(&sample)?).unwrap_err();
        assert!(format!("{error:#}").contains("integer bounds"), "{error:#}");
    }
    sample.nodes[0].x = 9_007_199_254_740_992;
    sample.nodes[0].width = 320;
    let scene = JsonCanvas::import(&facet_json::to_string(&sample)?)?;
    let doc = CanvasDocument::open(scene)?;
    let exact = JsonCanvas::export(&doc, &HashMap::new(), false)?;
    assert_eq!(facet_json::from_str::<JsonCanvas>(&exact)?, sample);
    Ok(())
}

#[test]
fn warn_on_malformed_optional_values_but_keep_them_in_editable_scenes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let mut scene = JsonCanvas::import(SAMPLE)?;
    let edge = scene.elements.last_mut().unwrap().make_mut();
    edge.remove("customData");
    set(edge, "startBinding", &"future binding")?;
    set(edge, "endBinding", &Option::<u8>::None)?;
    set(&mut scene.header, "appState", &"future state")?;
    let doc = CanvasDocument::open(scene)?;
    let warnings = &doc.drawing().warnings;
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].contains("startBinding"));
    assert!(warnings[1].contains("appState"));
    let output = doc.scene().excalidraw_json(&store.assets())?;
    assert!(output.contains("future binding"));
    assert!(output.contains("future state"));
    Ok(())
}

#[test]
fn compact_cards_retain_prefixes_and_windows_line_endings_in_the_source() -> Result<()> {
    let mut sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
    sample.nodes[0].width = 130;
    sample.nodes[0].label = Some("Infrastructure planning and delivery".into());
    sample.nodes[0].background_style = Some(super::JsonCanvasBackgroundStyle::Other(
        "future-tile".into(),
    ));
    sample.nodes[2].height = 48;
    sample.nodes[2].file = Some("operations-and-architecture/runbook.pdf".into());
    sample.nodes[3].text = Some("Notes\r\n- [Read me](doc.md)\r\nNext".into());
    let json = facet_json::to_string(&sample)?;
    let doc = CanvasDocument::open(JsonCanvas::import(&json)?)?;
    let items = &doc.drawing().elements;
    for (i, prefix) in [(0, "Infr"), (2, "oper")] {
        let card = items[i].card.as_ref().unwrap();
        let display = &card.lines.last().unwrap().text;
        assert!(
            display.starts_with(prefix) && display.ends_with('…'),
            "{display}"
        );
        assert!(card.abbreviated);
    }
    let links = &items[3].card.as_ref().unwrap().lines;
    assert_eq!(links[1].text, "•  Read me");
    assert_eq!(
        facet_json::from_str::<JsonCanvas>(&JsonCanvas::export(&doc, &HashMap::new(), false)?)?,
        sample
    );
    Ok(())
}

#[test]
fn moving_an_attached_edge_only_through_its_nodes_keeps_the_curve_and_ids() -> Result<()> {
    let sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
    let original = &sample.edges[0];
    let doc = CanvasDocument::open(JsonCanvas::import(SAMPLE)?)?;
    let mut ids = vec![original.id.clone()];
    let edge_only = doc.apply(&[CanvasAction::Select { ids: ids.clone() }])?;
    let movement = CanvasAction::Move { delta: [20., -7.] };
    let error = edge_only
        .apply(std::slice::from_ref(&movement))
        .unwrap_err();
    assert!(format!("{error:#}").contains("connected node"));
    ids.push(original.from_node.clone());
    let mut changed = doc.apply(&[CanvasAction::Select { ids: ids.clone() }, movement])?;
    let mut expected = sample.clone();
    expected.nodes[2].x += 20;
    expected.nodes[2].y -= 7;
    for _ in 0..2 {
        let item = changed.drawing().element(&original.id).unwrap();
        assert_eq!(
            item.bindings[0].as_ref().unwrap().element_id,
            original.from_node
        );
        assert_eq!(
            item.bindings[1].as_ref().unwrap().element_id,
            original.to_node
        );
        assert!(item.path().len() > 2);
        assert_eq!(
            facet_json::from_str::<JsonCanvas>(&JsonCanvas::export(
                &changed,
                &HashMap::new(),
                false
            )?)?,
            expected
        );
        // A third-party save may remove CT's header and Excalidraw bindings.
        // The edge record still identifies both endpoint nodes.
        let mut scene = changed.scene().clone();
        scene.header.remove("ctJsonCanvas");
        let arrow = scene.elements.last_mut().unwrap().make_mut();
        arrow.remove("startBinding");
        arrow.remove("endBinding");
        changed = CanvasDocument::open(scene)?.apply(&[
            CanvasAction::Select { ids: ids.clone() },
            CanvasAction::Move { delta: [3., 0.] },
        ])?;
        expected.nodes[2].x += 3;
    }
    ids.push(original.to_node.clone());
    let doubled = doc.apply(&[
        CanvasAction::Select { ids },
        CanvasAction::Duplicate { delta: [55., 50.] },
    ])?;
    let result: JsonCanvas =
        facet_json::from_str(&JsonCanvas::export(&doubled, &HashMap::new(), false)?)?;
    assert_eq!(result.edges.len(), 2);
    assert_ne!(result.edges[0].from_node, result.edges[1].from_node);
    assert_ne!(result.edges[0].to_node, result.edges[1].to_node);
    Ok(())
}

#[test]
fn rotated_card_edits_sync_metadata_and_invalid_metrics_cannot_reach_paint() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let mut scene = JsonCanvas::import(SAMPLE)?;
    set(scene.elements[3].make_mut(), "angle", &0.125)?;
    let doc = CanvasDocument::open(scene.clone())?;
    let text = &doc.drawing().elements[3];
    assert!(text.card.is_none());
    let edited = doc.apply(&[
        CanvasAction::Select {
            ids: vec![text.id.clone()],
        },
        CanvasAction::SetText {
            text: "Public notes".into(),
        },
    ])?;
    assert_eq!(edited.selected().unwrap().bounds, text.bounds);
    assert!(
        !edited
            .scene()
            .excalidraw_json(&store.assets())?
            .contains("github.com/obsidianmd")
    );
    assert!(JsonCanvas::export(&edited, &HashMap::new(), false).is_err());
    let mut malformed = scene.clone();
    set(malformed.elements[2].make_mut(), "strokeWidth", &-1.)?;
    assert!(CanvasDocument::open(malformed).is_err());
    let mut invalid = scene.clone();
    set(invalid.elements[0].make_mut(), "angle", &"not a number")?;
    assert!(CanvasDocument::open(invalid).is_err());
    let mut data = SceneFields::new();
    set(&mut data, "ctJsonNode", &"damaged")?;
    set(scene.elements[3].make_mut(), "customData", &data)?;
    let error = CanvasDocument::open(scene).unwrap_err();
    assert!(format!("{error:#}").contains("CT JSON Canvas node"));
    Ok(())
}

#[test]
fn text_card_edits_replace_both_live_copies_without_resizing_or_moving_ports() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("library"));
    let mut sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
    let initial = store.create("Card wording".parse()?, None, JsonCanvas::import(SAMPLE)?)?;
    let id = sample.nodes[3].id.clone();
    let mut saved = initial;
    for value in ["Revised link\n- [Docs](local.md)", ""] {
        saved = store.apply(
            &saved,
            &[
                CanvasAction::Select {
                    ids: vec![id.clone()],
                },
                CanvasAction::SetText { text: value.into() },
            ],
        )?;
        sample.nodes[3].text = Some(value.into());
        let portable = saved.document.scene().excalidraw_json(&store.assets())?;
        assert!(!portable.contains("github.com/obsidianmd/"));
        let reopened = CanvasDocument::open(super::CanvasScene::import_excalidraw(
            &portable,
            &store.assets(),
        )?)?;
        let out = JsonCanvas::export(&reopened, &HashMap::new(), false)?;
        assert_eq!(facet_json::from_str::<JsonCanvas>(&out)?, sample);
        assert_eq!(
            reopened.drawing().element(&id).unwrap().text.as_deref(),
            Some(value)
        );
    }
    let initial = store.open_at(saved.summary.id, Some(0))?;
    let export = initial.document.scene().excalidraw_json(&store.assets())?;
    assert!(export.contains("github.com/obsidianmd/"));
    Ok(())
}

#[test]
fn node_cards_and_side_aware_edges_preserve_the_official_sample() -> Result<()> {
    let sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
    let doc = CanvasDocument::open(JsonCanvas::import(SAMPLE)?)?;
    let drawing = doc.drawing();
    let group = drawing.element(&sample.nodes[0].id).unwrap();
    let title = &group.card.as_ref().unwrap().lines[0];
    assert!(title.position[1] < 0.);
    assert!(
        group
            .visible_bounds()
            .contains([group.bounds.x, group.bounds.y + title.position[1]])
    );
    assert_eq!(
        drawing
            .hit([group.bounds.x + 45., group.bounds.y - 15.], 1.)
            .unwrap()
            .id,
        group.id
    );
    let file = drawing.element(&sample.nodes[2].id).unwrap();
    assert!(file.card.as_ref().unwrap().badge.is_some());
    assert_eq!(file.reference.as_deref(), sample.nodes[2].file.as_deref());
    let links = drawing.element(&sample.nodes[3].id).unwrap();
    let card = links.card.as_ref().unwrap();
    assert_eq!(card.kind, CanvasCardKind::Text);
    assert!(card.abbreviated);
    assert!(card.lines.iter().any(|l| l.text.contains("Github")));
    assert_eq!(links.text, sample.nodes[3].text);
    for line in &card.lines {
        assert!(line.position[0] > 0. && line.position[0] < links.bounds.width);
        assert!(line.position[1] + line.size < links.bounds.height);
    }
    let edge = drawing.element(&sample.edges[0].id).unwrap();
    let path = edge.path();
    assert_eq!(edge.points.len(), 2);
    assert!(path.len() > 2);
    assert_eq!(path.first(), edge.points.first());
    assert_eq!(path.last(), edge.points.last());
    let left = path[0];
    let first = path[1];
    let right = path[path.len() - 1];
    let last = path[path.len() - 2];
    // Both anchors are on vertical sides, so the line leaves and arrives horizontally.
    assert!(first[0] > left[0] && (first[1] - left[1]).abs() < 1.);
    assert!(last[0] < right[0] && (right[1] - last[1]).abs() < 1.);
    assert!(path.iter().all(|&p| edge.visible_bounds().contains(p)));
    assert_eq!(drawing.hit(path[path.len() / 2], 2.).unwrap().id, edge.id);
    let file_out = JsonCanvas::export(&doc, &HashMap::new(), false)?;
    assert_eq!(facet_json::from_str::<JsonCanvas>(&file_out)?, sample);
    Ok(())
}

#[test]
fn caption_edits_survive_history_and_keep_extensions_in_both_formats() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("library"));
    let sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
    let mut root: SceneFields = facet_json::from_str(SAMPLE)?;
    let mut edges: Vec<SceneFields> = facet_json::from_str(root["edges"].as_str())?;
    set(&mut edges[0], "existingVendorFlag", &u64::MAX)?;
    set(&mut root, "edges", &edges)?;
    let scene = JsonCanvas::import(&facet_json::to_string(&root)?)?;
    let initial = store.create("Captions".parse()?, None, scene)?;
    let label = "Owner & <review>";
    let selected = |id| CanvasAction::Select { ids: vec![id] };
    let group = sample.nodes[0].id.clone();
    let edge = sample.edges[0].id.clone();
    let updated = store.apply(
        &initial,
        &[
            selected(group.clone()),
            CanvasAction::SetText { text: label.into() },
            selected(edge.clone()),
            CanvasAction::SetText {
                text: "Next".into(),
            },
        ],
    )?;
    let portable = updated.document.scene().excalidraw_json(&store.assets())?;
    let doc = CanvasDocument::open(super::CanvasScene::import_excalidraw(
        &portable,
        &store.assets(),
    )?)?;
    let arrow = doc.drawing().element(&edge).unwrap();
    let caption = arrow.edge_caption.as_ref().unwrap();
    assert_eq!(caption.text, "Next");
    let corner = [caption.bounds.x + 1., caption.bounds.end()[1] - 1.];
    assert!(arrow.visible_bounds().contains(corner));
    assert_eq!(doc.drawing().hit(corner, 2.).unwrap().id, edge);
    assert!(arrow.hit(corner, 0.));
    let mut displaced = arrow.clone();
    displaced.edge_caption = None;
    assert!(
        !displaced.hit(corner, 0.),
        "Test must pick the text away from the curve"
    );
    for point in &mut displaced.points {
        point[1] += 100.;
    }
    displaced.bounds.y += 100.;
    displaced.layout_preview(arrow)?;
    let next = displaced.edge_caption.as_ref().unwrap().bounds;
    assert!((next.y - caption.bounds.y - 100.).abs() < 1e-6);
    assert!(!displaced.hit(corner, 0.));
    let result = JsonCanvas::export(&doc, &HashMap::new(), false)?;
    assert!(result.contains(&u64::MAX.to_string()));
    let changed: JsonCanvas = facet_json::from_str(&result)?;
    let mut expected = sample.clone();
    expected.nodes[0].label = Some(label.into());
    expected.edges[0].label = Some("Next".into());
    assert_eq!(changed, expected);
    let cleared = doc.apply(&[
        selected(edge),
        CanvasAction::SetText {
            text: String::new(),
        },
    ])?;
    let without = JsonCanvas::export(&cleared, &HashMap::new(), false)?;
    assert!(
        facet_json::from_str::<JsonCanvas>(&without)?.edges[0]
            .label
            .is_none()
    );
    let previous = store.open_at(updated.summary.id, Some(0))?;
    assert_eq!(
        previous.document.drawing().element(&group).unwrap().text,
        sample.nodes[0].label
    );
    let svg = dir.path().join("cards.svg");
    let png = dir.path().join("cards.png");
    CancellationToken::new()
        .with_scope(|scope| store.export(&updated, &svg, CanvasExportOptions::default(), &scope))?;
    CancellationToken::new()
        .with_scope(|scope| store.export(&updated, &png, CanvasExportOptions::default(), &scope))?;
    let xml = fs::read_to_string(&svg)?;
    for label in [
        "Owner &amp; &lt;review&gt;",
        "FILE",
        "_site/logo.svg",
        "Github",
        "Next",
    ] {
        assert!(xml.contains(label), "Missing {label}");
    }
    let line = xml
        .split("<text ")
        .find(|line| line.contains(">Next</text>"))
        .unwrap();
    assert!(line.contains(r#"text-anchor="middle""#));
    assert!(!xml.contains("<review>"));
    assert!(!xml.contains("xlink:href="));
    assert!(!xml.contains("github.com/"));
    let raster = image::open(&png)?.into_rgba8();
    assert!(raster.pixels().any(|p| p[2] > p[0].saturating_add(10)));
    assert!(raster.pixels().any(|p| p[0] < 45 && p[1] < 60 && p[2] < 80));
    Ok(())
}

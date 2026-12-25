use super::CanvasAction;
use super::CanvasDocument;
use super::CanvasStore;
use super::JsonCanvas;
use super::JsonCanvasNodeKind;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use eyre::Result;
use std::collections::HashMap;
use std::fs;

const SAMPLE: &str = include_str!("../../tests/fixtures/jsoncanvas/sample.canvas");

#[test]
fn text_card_edits_replace_both_live_copies_without_resizing_or_moving_ports() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("library"));
    let mut sample: JsonCanvas = facet_json::from_str(SAMPLE)?;
    let initial = store.create("Card wording".into(), None, JsonCanvas::import(SAMPLE)?)?;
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
    assert_eq!(file.reference.as_ref(), sample.nodes[2].file.as_ref());
    let links = drawing.element(&sample.nodes[3].id).unwrap();
    let card = links.card.as_ref().unwrap();
    assert_eq!(card.kind, JsonCanvasNodeKind::Text);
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
    let initial = store.create("Captions".into(), None, scene)?;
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
    displaced.layout_json_preview(arrow)?;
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
    store.export(&updated, &svg, false)?;
    store.export(&updated, &png, false)?;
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

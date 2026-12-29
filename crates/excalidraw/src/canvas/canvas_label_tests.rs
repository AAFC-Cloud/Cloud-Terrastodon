use super::CanvasAction;
use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasExportOptions;
use super::CanvasHistoryAction;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasStore;
use super::JsonCanvas;
use crate::ExcalidrawElementId;
use crate::ExcalidrawInteractiveDocument;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::fs;
use teamy_cancellation::CancellationToken;

fn caption(doc: &CanvasDocument) -> &CanvasElement {
    let owner = doc.selected().unwrap();
    doc.drawing().label_for(&owner.id).unwrap()
}

fn assert_centered(label: &CanvasElement, owner: &CanvasElement) {
    let [x, y] = label.bounds.center();
    let [cx, cy] = owner.bounds.center();
    assert!((x - cx).hypot(y - cy) < 1e-9, "{x},{y} vs {cx},{cy}");
}

fn label(value: &str) -> CanvasAction {
    CanvasAction::Label {
        text: value.to_owned(),
    }
}

fn reciprocal(doc: &CanvasDocument, target: &ExcalidrawElementId) -> Result<Vec<SceneFields>> {
    let record = doc
        .scene()
        .elements
        .iter()
        .find(|fields| string(fields, "id").as_ref() == Some(&target.0))
        .unwrap();
    Ok(facet_json::from_str(record["boundElements"].as_str())?)
}

#[test]
fn opacity_includes_bound_text_but_other_style_properties_stay_on_the_owner() -> Result<()> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([0., 0.], [180., 80.]),
        },
        label("Faded"),
    ])?;
    let style = |percent| CanvasAction::Style {
        stroke: Some("#e03131".into()),
        fill: Some("#d0ebff".into()),
        weight: Some(3.),
        pattern: None,
        rounded: Some(true),
        opacity: Some(percent),
    };
    let faded = doc.apply(&[style(45u8.try_into()?)])?;
    let text = caption(&faded);
    assert_eq!(text.opacity, 0.45);
    assert_eq!(faded.selected().unwrap().opacity, 0.45);
    assert_eq!(text.stroke, caption(&doc).stroke);
    assert_eq!(text.fill, caption(&doc).fill);
    assert_eq!(text.weight, caption(&doc).weight);
    assert_eq!(faded.selected().unwrap().stroke, "#e03131");
    let renewed = faded.apply(&[label(""), label("New label")])?;
    assert_eq!(caption(&renewed).opacity, 0.45);
    assert_eq!(caption(&doc).opacity, 1.);
    Ok(())
}

#[test]
fn wrapping_reflows_from_original_and_selecting_the_label_moves_the_container() -> Result<()> {
    let wording = "Review launch plan\nCafe\u{301} 👩‍💻";
    for kind in [
        CanvasElementKind::Rectangle,
        CanvasElementKind::Diamond,
        CanvasElementKind::Ellipse,
    ] {
        let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Shape {
                kind,
                bounds: CanvasRect::between([10., 30.], [120., 72.]),
            },
            label(wording),
        ])?;
        let text = caption(&doc);
        let owner = doc.selected().unwrap();
        assert_eq!(text.label.as_ref().unwrap().original, wording);
        assert!(text.text.as_ref().unwrap().contains("👩‍💻"));
        assert!(text.text.as_ref().unwrap().contains("e\u{301}"));
        assert!(text.text.as_ref().unwrap().lines().count() > 2);
        assert_centered(text, owner);
        assert!(owner.bounds.height >= text.bounds.height + 10.);
        assert_eq!(
            doc.drawing().hit(text.bounds.center(), 1.).unwrap().id,
            owner.id
        );
        let references = reciprocal(&doc, &owner.id)?;
        assert_eq!(references.len(), 1);
        assert_eq!(string(&references[0], "type").as_deref(), Some("text"));
        assert_eq!(string(&references[0], "id").as_ref(), Some(&text.id.0));
        let moved = doc.apply(&[
            CanvasAction::Select {
                ids: vec![text.id.clone(), owner.id.clone()],
            },
            CanvasAction::Move { delta: [-82., 24.] },
        ])?;
        assert_eq!(moved.selection, doc.selection);
        assert_eq!(caption(&moved).bounds, text.bounds.translated([-82., 24.]));
        let wide = moved.apply(&[CanvasAction::Resize {
            bounds: CanvasRect::between([5., 7.], [650., 155.]),
        }])?;
        assert_eq!(caption(&wide).text.as_deref(), Some(wording));
        let edited = wide.apply(&[label("Approved")])?;
        assert_eq!(caption(&edited).id, text.id);
        assert_eq!(caption(&edited).text.as_deref(), Some("Approved"));
        assert_centered(caption(&edited), edited.selected().unwrap());
        let unbound = edited.apply(&[CanvasAction::UnbindLabel])?;
        assert!(unbound.selected().unwrap().label.is_none());
        assert_eq!(unbound.selected().unwrap().id, text.id);
        assert!(reciprocal(&unbound, &owner.id)?.is_empty());
        let removed = edited.apply(&[label("")])?;
        assert!(reciprocal(&removed, &owner.id)?.is_empty());
        assert_eq!(removed.drawing().elements.len(), 1);
        assert_eq!(removed.scene().elements.len(), 2);
        assert!(removed.apply(&[CanvasAction::UnbindLabel]).is_err());
    }
    Ok(())
}

#[test]
fn labels_stay_with_an_arrow_and_its_targets_across_copy_delete_and_undo() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let blank = store.create("Review".parse()?, None, CanvasScene::blank()?)?;
    let original = store.apply(
        &blank,
        &[
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([-108., -24.], [-6., 24.]),
            },
            label("Check"),
            CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points: vec![[0., 0.], [30., 0.], [30., 120.]],
                curved: false,
                bind: true,
            },
            label("Yes"),
        ],
    )?;
    let root = &original.document;
    let parent = &root.drawing().elements[0];
    assert_eq!(reciprocal(root, &parent.id)?.len(), 2);
    assert_eq!(caption(root).bounds.center(), [30., 45.]);
    let bent = store.apply(
        &original,
        &[CanvasAction::SetPoint {
            index: 2,
            at: [30., 180.],
            bind: false,
        }],
    )?;
    assert_eq!(caption(&bent.document).bounds.center(), [30., 75.]);
    let copied = store.apply(
        &bent,
        &[
            CanvasAction::SelectAll,
            CanvasAction::Duplicate { delta: [200., 32.] },
        ],
    )?;
    assert_eq!(copied.document.selection.len(), 2);
    let items = &copied.document.drawing().elements;
    assert_eq!(items.len(), 8);
    assert_eq!(items[5].selection_id(), &items[4].id);
    assert_eq!(items[7].selection_id(), &items[6].id);
    assert_eq!(
        items[6].bindings[0].as_ref().unwrap().element_id,
        items[4].id
    );
    assert_eq!(reciprocal(&copied.document, &items[4].id)?.len(), 2);
    let deleted = store.apply(&copied, &[CanvasAction::Delete])?;
    assert_eq!(deleted.document.drawing(), bent.document.drawing());
    let restored =
        store.change_history(&store.open(deleted.summary.id)?, CanvasHistoryAction::Undo)?;
    assert_eq!(restored.document.drawing(), copied.document.drawing());
    let saved = restored.document.scene().excalidraw_json(&store.assets())?;
    let reopened = CanvasDocument::open(CanvasScene::import_excalidraw(&saved, &store.assets())?)?;
    assert_eq!(reopened.drawing(), restored.document.drawing());
    Ok(())
}

#[test]
fn moving_an_existing_ct_label_preserves_its_inset_frame_and_unknown_fields() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let assets = CanvasStore::new(temp.path().to_owned()).assets();
    let mut scene = CanvasScene::import_excalidraw(
        &ExcalidrawInteractiveDocument::demo()?.to_json()?,
        &assets,
    )?;
    let fields = scene
        .elements
        .iter_mut()
        .find(|f| string(f, "id").as_deref() == Some("log-selector-label"))
        .unwrap();
    set(fields.make_mut(), "futureProperty", &"preserved")?;
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::Select {
        ids: vec![ExcalidrawElementId("log-selector-label".into())],
    }])?;
    let original = caption(&doc);
    assert_eq!(doc.selected().unwrap().id.0, "log-selector");
    let next = doc.apply(&[CanvasAction::Move { delta: [12., -41.] }])?;
    assert_eq!(
        caption(&next).bounds,
        original.bounds.translated([12., -41.])
    );
    let target = next
        .scene()
        .elements
        .iter()
        .find(|f| string(f, "id").as_ref() == Some(&original.id.0))
        .unwrap();
    assert_eq!(
        string(target, "futureProperty").as_deref(),
        Some("preserved")
    );
    assert_eq!(string(target, "frameId").as_deref(), Some("logs-frame"));
    Ok(())
}

#[test]
fn static_and_json_exports_keep_labels_with_their_meaning() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().join("library"));
    let blank = store.create("Review".parse()?, None, CanvasScene::blank()?)?;
    let doc = store.apply(
        &blank,
        &[
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([0., 0.], [162., 110.]),
            },
            label("Plan & review"),
            CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points: vec![[168., 55.], [320., 87.], [476., 12.]],
                curved: true,
                bind: true,
            },
            label("Ship <v1>"),
        ],
    )?;
    let svg = temp.path().join("diagram.svg");
    CancellationToken::new()
        .with_scope(|scope| store.export(&doc, &svg, CanvasExportOptions::default(), &scope))?;
    let xml = fs::read_to_string(svg)?;
    assert!(xml.contains("Plan &amp; review"));
    assert!(xml.contains("Ship &lt;v1&gt;"));
    assert!(xml.contains("text-anchor=\"middle\""));
    let png = temp.path().join("diagram.png");
    CancellationToken::new().with_scope(|scope| {
        store.export(
            &doc,
            &png,
            CanvasExportOptions {
                embed_scene: true,
                ..Default::default()
            },
            &scope,
        )
    })?;
    assert_eq!(
        store.import(&png)?.document.drawing(),
        doc.document.drawing()
    );
    let canvas = temp.path().join("diagram.canvas");
    assert!(
        CancellationToken::new()
            .with_scope(|scope| store.export(&doc, &canvas, CanvasExportOptions::default(), &scope))
            .is_err()
    );
    assert!(!canvas.exists());
    CancellationToken::new().with_scope(|scope| {
        store.export(
            &doc,
            &canvas,
            CanvasExportOptions {
                allow_lossy: true,
                ..Default::default()
            },
            &scope,
        )
    })?;
    let converted: JsonCanvas = facet_json::from_str(&fs::read_to_string(canvas)?)?;
    assert_eq!(converted.nodes.len(), 2); // Shape and the arrow's free end.
    assert_eq!(converted.nodes[0].label.as_deref(), Some("Plan & review"));
    assert_eq!(converted.edges[0].label.as_deref(), Some("Ship <v1>"));
    assert_eq!(converted.edges[0].from_node, converted.nodes[0].id);
    Ok(())
}

#[test]
fn selectable_fonts_reflow_text_and_labels() -> Result<()> {
    use super::CanvasTypeface;
    assert_eq!(
        facet_json::from_str::<CanvasAction>(r#"{"op":"set_font","family":"Sketch"}"#)?,
        CanvasAction::SetFont {
            family: CanvasTypeface::Sketch
        }
    );
    let doc = CanvasDocument::open(CanvasScene::blank()?)?;
    let text = doc.apply(&[CanvasAction::Text {
        at: [0., 0.],
        text: "iiiWWW".into(),
    }])?;
    let shape = doc.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([0., 0.], [150., 70.]),
        },
        label("hello world"),
    ])?;
    let mut mixed = shape.apply(&[CanvasAction::Text {
        at: [250., 40.],
        text: "Standalone".into(),
    }])?;
    mixed.selection.extend(shape.selection.clone());
    let changed = mixed.apply(&[CanvasAction::SetFont {
        family: CanvasTypeface::Mono,
    }])?;
    assert_eq!(changed.selection, mixed.selection);
    assert_eq!(changed.selected_text().count(), 2);
    assert!(
        changed
            .selected_text()
            .all(|(_, text)| text.typeface == CanvasTypeface::Mono)
    );
    assert_centered(
        changed.drawing().label_for(&shape.selection[0]).unwrap(),
        changed.drawing().element(&shape.selection[0]).unwrap(),
    );
    for family in [
        CanvasTypeface::Mono,
        CanvasTypeface::Sketch,
        CanvasTypeface::Excalifont,
    ] {
        let changed = text.apply(&[CanvasAction::SetFont { family }])?;
        assert_eq!(changed.selected().unwrap().typeface, family);
        assert_ne!(
            changed.selected().unwrap().bounds.width,
            text.selected().unwrap().bounds.width
        );
        let changed = shape.apply(&[CanvasAction::SetFont { family }])?;
        assert_eq!(caption(&changed).typeface, family);
        assert_centered(caption(&changed), changed.selected().unwrap());
    }
    Ok(())
}

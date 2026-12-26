use crate::CanvasAction;
use crate::CanvasClipboard;
use crate::CanvasDocument;
use crate::CanvasElementKind;
use crate::CanvasHistoryAction;
use crate::CanvasImageMime;
use crate::CanvasRect;
use crate::CanvasScene;
use crate::CanvasStore;
use crate::JsonCanvas;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::custom_data;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::collections::HashMap;
use std::fs;
use std::ptr;
use teamy_cancellation::CancellationToken;

fn diagram() -> Result<CanvasDocument> {
    CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([0., 0.], [160., 88.]),
        },
        CanvasAction::Label {
            text: "Ready?".into(),
        },
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[166., 44.], [255., -12.], [320., 44.]],
            curved: true,
            bind: true,
        },
        CanvasAction::Label { text: "Yes".into() },
    ])
}

#[test]
fn selection_excludes_unrelated_assets_tombstones_and_outgoing_links() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let doc = diagram()?
        .insert_image(
            &assets,
            include_bytes!("../../tests/fixtures/excalidraw/smiley.png"),
            CanvasImageMime::Png,
            CanvasRect::between([800., 800.], [950., 950.]),
        )?
        .apply(&[
            CanvasAction::Text {
                at: [12., 20.],
                text: "deleted text".into(),
            },
            CanvasAction::Delete,
        ])?;
    let owner = doc.drawing().elements[0].id.clone();
    let arrow = doc.drawing().elements[2].id.clone();
    let selected = doc.apply(&[CanvasAction::Select {
        ids: vec![arrow.clone()],
    }])?;
    let clip = CanvasClipboard::copy(&selected)?;
    let source = &selected.scene().elements;
    assert!(
        !ptr::eq(&*source[2], &*clip.scene.elements[0]),
        "The arrow needs its outgoing reference removed"
    );
    assert!(
        ptr::eq(&*source[3], &*clip.scene.elements[1]),
        "The bound label still belongs to the same arrow"
    );
    let json = clip.to_text(&assets)?;
    assert!(json.contains("excalidraw/clipboard"));
    for private in [
        &owner.0[..],
        "Ready?",
        "deleted text",
        "data:image/",
        "appState",
    ] {
        assert!(!json.contains(private), "unselected content {private}");
    }
    let pasted = CanvasClipboard::read(&json, &assets)?
        .unwrap()
        .paste(&doc, [200., 160.])?;
    assert_eq!(pasted.drawing().elements.len(), 7);
    let copy = pasted.selected().unwrap();
    assert_ne!(copy.id, arrow);
    assert!(copy.bindings[0].is_none());
    assert_eq!(
        pasted
            .drawing()
            .label_for(&copy.id)
            .unwrap()
            .text
            .as_deref(),
        Some("Yes")
    );
    assert_eq!(
        pasted.drawing().element(&arrow).unwrap().bindings[0]
            .as_ref()
            .unwrap()
            .element_id,
        owner
    );
    let box_only = doc.apply(&[CanvasAction::Select { ids: vec![owner] }])?;
    let boxed = CanvasClipboard::copy(&box_only)?.to_text(&assets)?;
    assert!(!boxed.contains(&arrow.0));
    assert!(boxed.contains("Ready?"));
    Ok(())
}

#[test]
fn fitting_a_pasted_arrow_includes_its_wider_label() -> Result<()> {
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let arrow = blank.apply(&[
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[0., 0.], [30., 0.]],
            curved: false,
            bind: false,
        },
        CanvasAction::Label {
            text: "Proceed once all checks have completed".into(),
        },
    ])?;
    let pasted = CanvasClipboard::copy(&arrow)?.paste(&blank, [500., -300.])?;
    let fitted = pasted.apply(&[CanvasAction::Fit {
        selection: true,
        zoom_in: true,
    }])?;
    let bounds = fitted.viewport.bounds();
    let label = fitted
        .drawing()
        .label_for(&fitted.selected().unwrap().id)
        .unwrap();
    assert!(bounds.contains([label.bounds.x, label.bounds.y]));
    assert!(bounds.contains(label.bounds.end()));
    Ok(())
}

#[test]
fn portable_images_keep_source_bytes_across_stores_and_colliding_file_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let left = CanvasStore::new(dir.path().join("left")).assets();
    let right = CanvasStore::new(dir.path().join("right")).assets();
    let png = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let bounds = CanvasRect::between([0., 0.], [100., 60.]);
    let src = blank.insert_image(&left, png, CanvasImageMime::Png, bounds)?;
    let wire = CanvasClipboard::copy(&src)?.to_text(&left)?;
    let original = src.selected().unwrap().file_id.as_ref().unwrap();
    let mut target = src.scene().clone();
    let replacement = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>";
    let asset = super::CanvasAsset::new(original, right.store(replacement)?, CanvasImageMime::Svg)?;
    target.files.insert(original.clone(), asset);
    let dest = CanvasDocument::open(target)?;
    let pasted = CanvasClipboard::read(&wire, &right)?
        .unwrap()
        .paste(&dest, [200., 160.])?;
    let item = pasted.selected().unwrap();
    assert_eq!(item.bounds.center(), [200., 160.]);
    let id = item.file_id.as_ref().unwrap();
    assert_ne!(id, original);
    let asset = pasted.scene().asset(id).unwrap();
    assert_eq!(string(&asset.portable(&right)?, "id").as_ref(), Some(id));
    assert_eq!(right.read(asset.digest().unwrap())?, png);
    assert_eq!(
        right.read(pasted.scene().asset(original).unwrap().digest().unwrap())?,
        replacement
    );
    // Native revisions keep the format prefix and digest. Only the exchange
    // representation may carry the original image bytes inline.
    let native = facet_json::to_string(pasted.scene())?;
    assert!(native.contains("data:image/png;base64"));
    assert!(!native.contains("dataURL"));
    assert!(!native.contains("data:image/png;base64,"));
    assert!(
        pasted
            .scene()
            .excalidraw_json(&right)?
            .contains("data:image/png;base64,")
    );
    Ok(())
}

#[test]
fn failed_delivery_never_cuts_and_successful_transfer_is_undoable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("profile"));
    let src = store.save_copy("Source".parse()?, &diagram()?)?;
    let src = store.apply(&src, &[CanvasAction::SelectAll])?;
    let original = facet_json::to_string(src.document.scene())?;
    let clip = CanvasClipboard::copy(&src.document)?;
    for (before, copy) in src
        .document
        .scene()
        .elements
        .iter()
        .zip(&clip.scene.elements)
    {
        assert!(
            ptr::eq(&**before, &**copy),
            "Copying a complete diagram detached a record"
        );
    }
    assert_eq!(clip.scene.elements.len(), 4);
    assert!(
        store
            .copy_elements(&src, true, |_, _| Err(eyre::eyre!("Clipboard busy")))
            .is_err()
    );
    let malformed = CancellationToken::new()
        .with_scope(|scope| store.paste_elements(&src, "{", [0., 0.], &scope))
        .unwrap_err();
    assert!(malformed.chain().count() > 1);
    assert_eq!(store.open(src.summary.id)?.summary, src.summary);
    let path = dir.path().join("selection.json");
    let cancelled = CancellationToken::new().with_scope(|scope| {
        scope.request_cancel("Abandon staged cut");
        store.copy_elements_to(&src, &path, true, &scope)
    });
    assert!(
        cancelled
            .unwrap_err()
            .downcast_ref::<teamy_cancellation::CancellationError>()
            .is_some()
    );
    assert!(!path.exists());
    assert_eq!(store.open(src.summary.id)?.summary, src.summary);
    let copied = CancellationToken::new()
        .with_scope(|scope| store.copy_elements_to(&src, &path, false, &scope))?;
    assert_eq!(src.summary, copied.summary);
    assert!(
        CancellationToken::new()
            .with_scope(|scope| store.copy_elements_to(&src, &path, true, &scope))
            .is_err()
    );
    assert_eq!(store.open(src.summary.id)?.summary, src.summary);
    let mut wire = String::new();
    let cut = store.copy_elements(&src, true, |clip, assets| {
        wire = clip.to_text(assets)?;
        Ok(())
    })?;
    assert_eq!(wire, fs::read_to_string(path)?);
    assert_eq!(cut.summary.elements, 0);
    assert_eq!(facet_json::to_string(src.document.scene())?, original);
    let restored = store.change_history(&cut, CanvasHistoryAction::Undo)?;
    assert_eq!(restored.document.drawing(), src.document.drawing());
    let cancelled = CancellationToken::new().with_scope(|scope| {
        scope.request_cancel("Stop the selection transfer");
        store.paste_elements(&restored, &wire, [10., 80.], &scope)
    });
    assert!(
        cancelled
            .unwrap_err()
            .downcast_ref::<teamy_cancellation::CancellationError>()
            .is_some()
    );
    assert_eq!(store.open(restored.summary.id)?.summary, restored.summary);
    let pasted = CancellationToken::new()
        .with_scope(|scope| store.paste_elements(&restored, &wire, [10., 80.], &scope))?;
    assert_eq!(facet_json::to_string(restored.document.scene())?, original);
    assert_eq!(facet_json::to_string(src.document.scene())?, original);
    assert_eq!(pasted.document.selection.len(), 2);
    let items = &pasted.document.drawing().elements;
    assert_eq!(items.len(), 8);
    assert_ne!(items[4].id, items[0].id);
    assert_eq!(items[5].selection_id(), &items[4].id);
    assert_eq!(
        items[6].bindings[0].as_ref().unwrap().element_id,
        items[4].id
    );
    assert_eq!(items[7].selection_id(), &items[6].id);
    assert_eq!(
        store
            .change_history(&pasted, CanvasHistoryAction::Undo)?
            .document
            .drawing(),
        src.document.drawing()
    );
    Ok(())
}

#[test]
fn pasted_json_canvas_graph_reconnects_only_to_its_own_nodes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let scene = JsonCanvas::import(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?;
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
    let edge = doc.drawing().elements.iter().find(|e| e.json_edge).unwrap();
    let alone = doc.apply(&[CanvasAction::Select {
        ids: vec![edge.id.clone()],
    }])?;
    assert!(CanvasClipboard::copy(&alone).is_err());
    let copy = doc.apply(&[CanvasAction::Duplicate { delta: [1000., 0.] }])?;
    let nodes = copy.drawing().elements.len() - 2;
    assert!(
        copy.drawing().elements[..nodes]
            .iter()
            .all(|n| n.json_node.is_some())
    );
    assert_eq!(copy.drawing().elements[nodes].id, edge.id);
    assert_eq!(copy.selection.len(), doc.selection.len());
    assert!(copy.selection.iter().all(|id| !doc.selection.contains(id)));
    let graph: JsonCanvas =
        facet_json::from_str(&JsonCanvas::export(&copy, &HashMap::new(), false)?)?;
    assert_eq!(graph.edges.len(), 2);
    assert_ne!(graph.edges[0].from_node, graph.edges[1].from_node);
    assert_ne!(graph.edges[0].to_node, graph.edges[1].to_node);
    let empty = store.create("Graph".parse()?, None, CanvasScene::blank()?)?;
    let wire = CanvasClipboard::copy(&doc)?.to_text(&store.assets())?;
    let head = CancellationToken::new()
        .with_scope(|scope| store.paste_elements(&empty, &wire, [700., 300.], &scope))?;
    let graph: JsonCanvas =
        facet_json::from_str(&JsonCanvas::export(&head.document, &HashMap::new(), true)?)?;
    let id = &graph.edges[0].id;
    let first = head.document.drawing().element(id).unwrap().points[0];
    let moved = head.document.apply(&[
        CanvasAction::Select {
            ids: vec![graph.edges[0].from_node.clone()],
        },
        CanvasAction::Move { delta: [30., 5.] },
    ])?;
    assert_eq!(
        moved.drawing().element(id).unwrap().points[0],
        [first[0] + 30., first[1] + 5.]
    );
    Ok(())
}

#[test]
fn unrelated_json_is_text_and_unknown_element_fields_survive_a_scene_paste() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    for text in ["wording", "{\"elements\":[]}", "{\"type\":\"something\"}"] {
        assert!(CanvasClipboard::read(text, &assets)?.is_none());
    }
    for name in [
        "excalidraw",
        "excalidraw/clipboard",
        "excalidraw-api/clipboard",
    ] {
        let mut scene = diagram()?.scene().clone();
        set(&mut scene.header, "type", &name)?;
        for fields in &mut scene.elements {
            let fields = fields.make_mut();
            set(fields, "groupIds", &vec!["sample"])?;
            set(fields, "future", &u64::MAX)?;
        }
        let clip = CanvasClipboard::read(&scene.excalidraw_json(&assets)?, &assets)?.unwrap();
        let pasted = clip.paste(&CanvasDocument::open(CanvasScene::blank()?)?, [0., 0.])?;
        let groups = |row: &SceneFields| -> Vec<String> {
            facet_json::from_str(row["groupIds"].as_str()).unwrap()
        };
        let group = groups(&pasted.scene().elements[0]);
        assert_ne!(group, vec!["sample"]);
        for row in &pasted.scene().elements {
            assert_eq!(row["future"].as_str(), u64::MAX.to_string());
            assert_eq!(groups(row), group);
        }
    }
    Ok(())
}

#[test]
fn nonfinite_paste_positions_fail_before_extracting_clipboard_assets() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = CanvasStore::new(dir.path().join("source"));
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.insert_image(
        &source.assets(),
        include_bytes!("../../tests/fixtures/excalidraw/smiley.png"),
        CanvasImageMime::Png,
        CanvasRect::between([0., 0.], [16., 16.]),
    )?;
    let text = CanvasClipboard::copy(&doc)?.to_text(&source.assets())?;
    let destination = CanvasStore::new(dir.path().join("target"));
    let base = destination.create("Empty".parse()?, None, CanvasScene::blank()?)?;
    for at in [[f64::NAN, 0.], [0., f64::INFINITY]] {
        assert!(destination.paste_text(&base, text.clone(), at).is_err());
        assert!(
            CancellationToken::new()
                .with_scope(|scope| { destination.paste_elements(&base, &text, at, &scope) })
                .is_err()
        );
        assert!(!destination.assets().directory.exists());
        assert_eq!(destination.open(base.summary.id)?.summary, base.summary);
    }
    let saved = destination.paste_text(&base, text, [7., 8.])?;
    assert_eq!(saved.summary.elements, 1);
    assert_eq!(saved.document.selected().unwrap().bounds.center(), [7., 8.]);
    Ok(())
}

#[test]
#[expect(
    clippy::disallowed_types,
    reason = "This transport test needs a retained JSON null with whitespace that normal serialization removes."
)]
fn padded_null_relations_stay_absent_during_duplication_and_copy() -> Result<()> {
    use facet_json::RawJson;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let empty = CanvasDocument::open(CanvasScene::blank()?)?;
    let arrow = empty.apply(&[CanvasAction::Path {
        kind: CanvasElementKind::Arrow,
        points: vec![[5., 60.], [70., 60.]],
        curved: false,
        bind: false,
    }])?;
    let mut scene = arrow.scene().clone();
    let keys = ["startBinding", "endBinding", "boundElements", "groupIds"];
    for name in keys {
        scene.elements[0]
            .make_mut()
            .insert(name.into(), RawJson::from_owned(" \r\nnull\t".into()));
    }
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
    assert!(doc.drawing().warnings.is_empty());
    let copy = doc.apply(&[CanvasAction::Duplicate { delta: [10., 30.] }])?;
    assert_eq!(copy.drawing().elements.len(), 2);
    for fields in &copy.scene().elements {
        for name in keys {
            assert_eq!(fields[name].as_str().trim(), "null");
        }
    }
    let text = CanvasClipboard::copy(&doc)?.to_text(&assets)?;
    let recovered = CanvasClipboard::read(&text, &assets)?
        .unwrap()
        .paste(&empty, [50., 80.])?;
    assert!(recovered.drawing().warnings.is_empty());
    for name in keys {
        assert_eq!(recovered.scene().elements[0][name].as_str().trim(), "null");
    }
    Ok(())
}

#[test]
fn null_extensions_survive_copy_paste_without_creating_a_json_canvas_graph() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut scene = diagram()?.scene().clone();
    let mut data = SceneFields::new();
    set(&mut data, "ctJsonNode", &None::<u8>)?;
    set(&mut data, "ctJsonEdge", &None::<u8>)?;
    set(&mut data, "future", &u64::MAX)?;
    for fields in &mut scene.elements {
        set(fields.make_mut(), "customData", &data)?;
    }
    set(&mut scene.header, "ctJsonCanvas", &None::<u8>)?;
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
    let original = doc.scene().excalidraw_json(&assets)?;
    assert!(original.contains(r#""ctJsonCanvas":null"#));
    assert!(JsonCanvas::export(&doc, &HashMap::new(), false).is_err());
    JsonCanvas::export(&doc, &HashMap::new(), true)?;
    let text = CanvasClipboard::copy(&doc)?.to_text(&assets)?;
    let pasted = CanvasClipboard::read(&text, &assets)?
        .unwrap()
        .paste(&CanvasDocument::open(CanvasScene::blank()?)?, [100., 200.])?;
    assert!(!pasted.scene().header.contains_key("ctJsonCanvas"));
    let duplicate = pasted.apply(&[CanvasAction::Duplicate { delta: [400., 0.] }])?;
    let json = duplicate.scene().excalidraw_json(&assets)?;
    let result = CanvasScene::import_excalidraw(&json, &assets)?;
    assert_eq!(result.elements.len(), 2 * doc.scene().elements.len());
    for fields in &result.elements {
        assert_eq!(custom_data(fields)?.as_ref(), Some(&data));
    }
    Ok(())
}

#[test]
fn null_counterparts_keep_json_canvas_connections() -> Result<()> {
    let mut scene = JsonCanvas::import(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?;
    for fields in &mut scene.elements {
        let mut data = custom_data(fields)?.unwrap();
        let absent = if data.contains_key("ctJsonEdge") {
            "ctJsonNode"
        } else {
            "ctJsonEdge"
        };
        set(&mut data, absent, &None::<u8>)?;
        set(fields.make_mut(), "customData", &data)?;
    }
    let doc = CanvasDocument::open(scene)?.apply(&[
        CanvasAction::SelectAll,
        CanvasAction::Duplicate { delta: [1000., 0.] },
        CanvasAction::Move { delta: [10., 50.] },
    ])?;
    let graph: JsonCanvas =
        facet_json::from_str(&JsonCanvas::export(&doc, &HashMap::new(), false)?)?;
    assert_eq!(graph.edges.len(), 2);
    assert_ne!(graph.edges[0].from_node, graph.edges[1].from_node);
    assert_ne!(graph.edges[0].to_node, graph.edges[1].to_node);
    for fields in &doc.scene().elements {
        let data = custom_data(fields)?.unwrap();
        let n = data["ctJsonNode"].as_str() == "null";
        let e = data["ctJsonEdge"].as_str() == "null";
        assert_ne!(n, e);
    }
    Ok(())
}

#[test]
fn pasted_labels_do_not_move_protected_connectors() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    for (index, key) in [
        (1, "locked"),
        (2, "locked"),
        (2, "elbowed"),
        (2, "angle"),
        (3, "locked"),
    ] {
        let mut source = diagram()?.scene().clone();
        // An external authoring tool left less room than the first line.
        set(source.elements[0].make_mut(), "height", &14.)?;
        if key == "angle" {
            set(source.elements[index].make_mut(), key, &0.25)?;
        } else {
            set(source.elements[index].make_mut(), key, &true)?;
        }
        let original = CanvasDocument::open(source)?;
        let wire = original.scene().excalidraw_json(&assets)?;
        let pasted = CanvasClipboard::read(&wire, &assets)?
            .unwrap()
            .paste(&blank, [500., 260.])?;
        let owner = &pasted.drawing().elements[0];
        let arrow = &pasted.drawing().elements[2];
        assert_eq!(owner.bounds.height, 14.);
        assert_eq!(
            pasted
                .drawing()
                .label_for(&owner.id)
                .unwrap()
                .label
                .as_ref()
                .unwrap()
                .original,
            "Ready?"
        );
        assert!(
            pasted.drawing().label_for(&owner.id).unwrap().locked
                || arrow.locked
                || arrow.fixed_route
                || arrow.angle == 0.25
                || pasted.drawing().label_for(&arrow.id).unwrap().locked
        );
        assert_eq!(arrow.bindings[0].as_ref().unwrap().element_id, owner.id);
        assert_ne!(owner.id, original.drawing().elements[0].id);
        assert_eq!(
            arrow.points.len(),
            original.drawing().elements[2].points.len()
        );
        for (before, after) in original.drawing().elements[2]
            .points
            .iter()
            .zip(&arrow.points)
        {
            assert!(
                (after[0] - owner.bounds.x - before[0])
                    .hypot(after[1] - owner.bounds.y - before[1])
                    < 1e-7
            );
        }
        let reopened = CanvasDocument::open(pasted.scene().clone())?;
        assert_eq!(pasted.drawing(), reopened.drawing());
    }
    Ok(())
}

#[test]
fn upstream_clipboard_ellipse_reflows_overflowing_words_without_losing_the_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let input = include_str!("../../tests/fixtures/excalidraw/clipboard-ellipse.json");
    let clipboard = CanvasClipboard::read(input, &assets)?.unwrap();
    let doc = clipboard.paste(&CanvasDocument::open(CanvasScene::blank()?)?, [14., 65.])?;
    let ellipse = doc.selected().unwrap();
    assert_eq!(ellipse.kind, CanvasElementKind::Ellipse);
    let label = doc.drawing().label_for(&ellipse.id).unwrap();
    assert!(!label.label_overflows(ellipse));
    assert_eq!(ellipse.bounds.width, 166.);
    assert!(ellipse.bounds.height > 187.02);
    let original = &label.label.as_ref().unwrap().original;
    let fields = &doc.scene().elements[1];
    assert_eq!(fields["baseline"].as_str(), "168");
    assert_eq!(fields["fontFamily"].as_str(), "1");
    assert!(input.contains(original));
    assert_eq!(
        original.split_whitespace().collect::<Vec<_>>(),
        label
            .text
            .as_ref()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
    );
    let [x, y] = ellipse.bounds.center();
    assert!((x - 14.).hypot(y - 65.) < 1e-7);
    Ok(())
}

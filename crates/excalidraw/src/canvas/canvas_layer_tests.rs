use super::CanvasAction;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasLayerMove;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasStore;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::ptr;

fn box_action() -> CanvasAction {
    CanvasAction::Shape {
        kind: CanvasElementKind::Rectangle,
        bounds: CanvasRect::between([0., 0.], [200., 100.]),
    }
}

fn layer(direction: CanvasLayerMove) -> CanvasAction {
    CanvasAction::Layer { direction }
}

fn ids(doc: &CanvasDocument) -> Vec<ExcalidrawElementId> {
    doc.drawing()
        .elements
        .iter()
        .map(|item| item.id.clone())
        .collect()
}

#[test]
fn separated_selections_keep_their_paint_order_and_move_independently() -> Result<()> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&vec![box_action(); 6])?;
    let original = ids(&doc);
    let selection = [4, 1, 0].map(|i| original[i].clone()).to_vec();
    let selected = doc.apply(&[CanvasAction::Select {
        ids: selection.clone(),
    }])?;
    for (direction, expected) in [
        (CanvasLayerMove::Forward, [2, 0, 1, 3, 5, 4]),
        (CanvasLayerMove::Backward, [0, 1, 2, 4, 3, 5]),
        (CanvasLayerMove::Front, [2, 3, 5, 0, 1, 4]),
        (CanvasLayerMove::Back, [0, 1, 4, 2, 3, 5]),
    ] {
        let moved = selected.apply(&[layer(direction)])?;
        assert_eq!(moved.selection, selection);
        assert_eq!(ids(&moved), expected.map(|i| original[i].clone()));
        let top = moved.drawing().hit([40., 55.], 1.).unwrap();
        assert_eq!(top.id, original[expected[5]]);
    }
    Ok(())
}

#[test]
fn stepping_past_a_label_preserves_unmoved_indices_and_deleted_records() -> Result<()> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        box_action(),
        CanvasAction::Label {
            text: "Owner".into(),
        },
        box_action(),
        box_action(),
        box_action(),
    ])?;
    let original = ids(&doc);
    let mut scene = doc.scene().clone();
    // A deleted row between the container and its caption is not a step.
    let deleted = scene.elements.remove(4);
    scene.elements.insert(1, deleted);
    for i in [1, 4] {
        set(scene.elements[i].make_mut(), "isDeleted", &true)?;
    }
    for (i, row) in scene.elements.iter_mut().enumerate() {
        let row = row.make_mut();
        set(row, "index", &format!("a{i}"))?;
        set(row, "vendor", &u64::MAX)?;
    }
    let doc = CanvasDocument::open(scene.clone())?;
    let selected = doc.apply(&[CanvasAction::Select {
        ids: vec![original[2].clone()],
    }])?;
    assert!(selected.same_content(&selected.apply(&[layer(CanvasLayerMove::Front)])?));
    let original_wire = facet_json::to_string(selected.scene())?;
    let lower = selected.apply(&[layer(CanvasLayerMove::Backward)])?;
    assert_eq!(facet_json::to_string(selected.scene())?, original_wire);
    let rows = &lower.scene().elements;
    assert_eq!(&rows[1..4], &scene.elements[..3]);
    for (was, now) in [(0, 1), (1, 2), (2, 3), (4, 4)] {
        assert!(
            ptr::eq(&*scene.elements[was], &*rows[now]),
            "Layer change copied stationary element {was}"
        );
    }
    assert_eq!(string(&scene.elements[3], "index").as_deref(), Some("a3"));
    assert!(!ptr::eq(&*scene.elements[3], &*rows[0]));
    assert_eq!(rows[4], scene.elements[4]);
    assert!(!rows[0].contains_key("index"));
    assert_eq!(rows[0]["vendor"], scene.elements[3]["vendor"]);
    assert_eq!(
        lower.drawing().hit([100., 50.], 1.).unwrap().id,
        original[0]
    );
    let raised = doc.apply(&[
        CanvasAction::Select {
            ids: vec![original[1].clone()],
        },
        layer(CanvasLayerMove::Forward),
    ])?;
    assert_eq!(raised.selection, [original[0].clone()]);
    assert_eq!(ids(&raised), ids(&lower));
    let temp = tempfile::tempdir()?;
    let assets = CanvasStore::new(temp.path().to_owned()).assets();
    let wire = raised.scene().excalidraw_json(&assets)?;
    let opened = CanvasDocument::open(CanvasScene::import_excalidraw(&wire, &assets)?)?;
    assert_eq!(ids(&opened), ids(&raised));
    assert_eq!(
        opened.drawing().label_for(&original[0]).unwrap().id,
        original[1]
    );
    Ok(())
}

#[test]
fn groups_and_frames_are_single_steps_and_partial_moves_are_atomic() -> Result<()> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&vec![box_action(); 5])?;
    let original = ids(&doc);
    let mut scene = doc.scene().clone();
    set(
        scene.elements[1].make_mut(),
        "groupIds",
        &vec!["nested", "pair"],
    )?;
    set(scene.elements[2].make_mut(), "groupIds", &vec!["pair"])?;
    set(scene.elements[3].make_mut(), "frameId", &original[4])?;
    set(scene.elements[4].make_mut(), "type", &"frame")?;
    let doc = CanvasDocument::open(scene)?;
    let step = doc.apply(&[
        CanvasAction::Select {
            ids: vec![original[0].clone()],
        },
        layer(CanvasLayerMove::Forward),
    ])?;
    assert_eq!(ids(&step), [1, 2, 0, 3, 4].map(|i| original[i].clone()));
    let top = step.apply(&[layer(CanvasLayerMove::Forward)])?;
    assert_eq!(ids(&top), [1, 2, 3, 4, 0].map(|i| original[i].clone()));
    let group = top.apply(&[
        CanvasAction::Select {
            ids: vec![original[2].clone(), original[1].clone()],
        },
        layer(CanvasLayerMove::Forward),
    ])?;
    assert_eq!(ids(&group), [3, 4, 1, 2, 0].map(|i| original[i].clone()));
    assert_eq!(
        string(&group.scene().elements[0], "frameId"),
        Some(original[4].0.clone())
    );
    for i in [1, 3] {
        assert!(
            doc.apply(&[
                CanvasAction::Select {
                    ids: vec![original[i].clone()]
                },
                layer(CanvasLayerMove::Front),
            ])
            .is_err()
        );
        assert_eq!(ids(&doc), original);
    }
    Ok(())
}

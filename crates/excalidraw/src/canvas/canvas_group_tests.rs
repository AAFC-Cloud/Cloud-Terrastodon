use super::CanvasAction;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasHistoryAction;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasStore;
use super::JsonCanvas;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::set;
use eyre::Result;
use std::collections::HashMap;

fn rectangle(x: f64) -> CanvasAction {
    CanvasAction::Shape {
        kind: CanvasElementKind::Rectangle,
        bounds: CanvasRect::between([x, 0.], [x + 140., 80.]),
    }
}

fn ids(doc: &CanvasDocument) -> Vec<ExcalidrawElementId> {
    doc.drawing()
        .elements
        .iter()
        .map(|item| item.id.clone())
        .collect()
}

#[test]
fn grouping_keeps_labels_tombstones_and_unknown_fields_at_the_top_selected_layer() -> Result<()> {
    let original = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0.),
        CanvasAction::Label {
            text: "Start".into(),
        },
        rectangle(200.),
        rectangle(400.),
        rectangle(600.),
        rectangle(800.),
    ])?;
    let before = ids(&original);
    let mut scene = original.scene().clone();
    for (i, fields) in scene.elements.iter_mut().enumerate() {
        let fields = fields.make_mut();
        set(fields, "index", &format!("a{i}"))?;
        set(fields, "extra", &u64::MAX)?;
    }
    let mut tombstone = scene.elements.pop().unwrap();
    set(tombstone.make_mut(), "isDeleted", &true)?;
    scene.elements.insert(2, tombstone.clone());
    let base = CanvasDocument::open(scene)?;
    let grouped = base.apply(&[
        CanvasAction::Select {
            ids: vec![before[3].clone(), before[0].clone()],
        },
        CanvasAction::Group,
    ])?;
    assert_eq!(ids(&grouped), [2, 0, 1, 3, 4].map(|i| before[i].clone()));
    assert_eq!(grouped.scene().elements[0], tombstone);
    assert_eq!(grouped.scene().elements[1], base.scene().elements[3]);
    assert_eq!(grouped.scene().elements[5], base.scene().elements[5]);
    let entries = &grouped.drawing().elements;
    assert_eq!(entries[1].group_ids.len(), 1);
    assert_eq!(entries[1].group_ids, entries[2].group_ids);
    assert_eq!(entries[1].group_ids, entries[3].group_ids);
    for fields in &grouped.scene().elements[2..=4] {
        assert!(!fields.contains_key("index"));
        assert_eq!(fields["extra"].as_str(), u64::MAX.to_string());
    }
    assert!(!grouped.grouping().can_group());
    assert!(grouped.apply(&[CanvasAction::Group]).is_err());
    let moved = grouped.apply(&[
        CanvasAction::SelectGroups {
            ids: vec![before[1].clone()],
        },
        CanvasAction::Move { delta: [25., 40.] },
    ])?;
    assert_eq!(moved.selection, [before[0].clone(), before[3].clone()]);
    for item in &entries[1..=3] {
        let after = moved.drawing().element(&item.id).unwrap();
        assert_eq!(after.bounds.x, item.bounds.x + 25.);
        assert_eq!(after.bounds.y, item.bounds.y + 40.);
    }
    assert_eq!(moved.drawing().elements[0], entries[0]);
    Ok(())
}

#[test]
fn nested_groups_round_trip_and_duplicates_have_independent_group_ids() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let base = store.create("Steps".parse()?, None, CanvasScene::blank()?)?;
    let inner = store.apply(
        &base,
        &[
            rectangle(0.),
            rectangle(200.),
            CanvasAction::SelectAll,
            CanvasAction::Group,
        ],
    )?;
    let outer = store.apply(
        &inner,
        &[
            rectangle(400.),
            CanvasAction::SelectAll,
            CanvasAction::Group,
        ],
    )?;
    let original = ids(&outer.document);
    let groups = &outer.document.drawing().elements[0].group_ids;
    assert_eq!(groups.len(), 2);
    let text = outer.document.scene().excalidraw_json(&store.assets())?;
    let reopened = CanvasDocument::open(CanvasScene::import_excalidraw(&text, &store.assets())?)?;
    assert_eq!(reopened.scene(), outer.document.scene());
    let exact = reopened.apply(&[CanvasAction::Select {
        ids: vec![original[1].clone()],
    }])?;
    assert!(!exact.grouping().can_ungroup());
    assert!(exact.apply(&[CanvasAction::Ungroup]).is_err());
    let duplicate = exact.apply(&[
        CanvasAction::SelectGroups {
            ids: vec![original[1].clone(), original[0].clone()],
        },
        CanvasAction::Duplicate { delta: [0., 120.] },
    ])?;
    let copied = &duplicate.drawing().elements[3..];
    assert_eq!(duplicate.selection.len(), 3);
    assert_eq!(copied[0].group_ids, copied[1].group_ids);
    assert_eq!(copied[0].group_ids.len(), 2);
    assert!(copied[0].group_ids.iter().all(|id| !groups.contains(id)));
    assert_eq!(copied[2].group_ids, copied[0].group_ids[1..]);
    let split = store.apply(&outer, &[CanvasAction::Ungroup])?;
    assert_eq!(split.document.drawing().elements[0].group_ids, groups[..1]);
    assert!(split.document.drawing().elements[2].group_ids.is_empty());
    let choose_inner = split.document.apply(&[CanvasAction::SelectGroups {
        ids: vec![original[0].clone()],
    }])?;
    assert_eq!(choose_inner.selection, original[..2]);
    let undone = store.change_history(&split, CanvasHistoryAction::Undo)?;
    assert_eq!(undone.document.scene(), outer.document.scene());
    let redone = store.change_history(&undone, CanvasHistoryAction::Redo)?;
    assert_eq!(redone.document.scene(), split.document.scene());
    Ok(())
}

#[test]
fn grouped_batch_carries_a_new_label_and_checks_existing_locks_at_commit() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0.),
        rectangle(320.),
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[146., 40.], [314., 40.]],
            curved: false,
            bind: true,
        },
    ])?;
    let mut scene = base.scene().clone();
    set(scene.elements[2].make_mut(), "locked", &true)?;
    let original = CanvasDocument::open(scene.clone())?;
    let first = original.drawing().elements[0].id.clone();
    let arrow = original.drawing().elements[2].id.clone();
    let mut batch = vec![
        CanvasAction::SelectAll,
        CanvasAction::Group,
        rectangle(700.),
        CanvasAction::Label {
            text: "Review".into(),
        },
        CanvasAction::Move { delta: [15.5, -8.] },
    ];
    let next = original.apply(&batch)?;
    let added = next.selected().unwrap();
    assert_eq!([added.bounds.x, added.bounds.y], [715.5, -8.]);
    assert!(added.group_ids.is_empty());
    assert_eq!(
        next.drawing().label_for(&added.id).unwrap().text.as_deref(),
        Some("Review")
    );
    assert_eq!(next.drawing().element(&first).unwrap().group_ids.len(), 1);
    assert_eq!(
        next.drawing(),
        CanvasDocument::open(next.scene().clone())?.drawing()
    );

    // An indirect edit of the locked connector invalidates the entire batch.
    batch.push(CanvasAction::Select { ids: vec![first] });
    batch.push(CanvasAction::Move { delta: [0., 60.] });
    let Err(error) = original.apply(&batch) else {
        panic!("A late move changed the locked arrow");
    };
    let error = error.to_string();
    assert!(
        error.contains("locked") && error.contains(&arrow.0),
        "{error}"
    );
    assert_eq!(original.scene(), &scene);
    Ok(())
}

#[test]
fn grouping_never_rewrites_locked_members_unreadable_ids_or_a_different_frame() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0.),
        rectangle(200.),
        rectangle(400.),
    ])?;
    let mut scene = base.scene().clone();
    set(scene.elements[1].make_mut(), "frameId", &"frame")?;
    let framed = CanvasDocument::open(scene.clone())?;
    assert!(
        framed
            .apply(&[CanvasAction::SelectAll, CanvasAction::Group])
            .is_err()
    );
    assert_eq!(framed.scene(), &scene);
    let mut scene = base.scene().clone();
    set(scene.elements[0].make_mut(), "groupIds", &["plan"])?;
    set(scene.elements[1].make_mut(), "groupIds", &["plan"])?;
    set(scene.elements[1].make_mut(), "locked", &true)?;
    let locked = CanvasDocument::open(scene.clone())?.apply(&[CanvasAction::SelectAll])?;
    assert!(locked.apply(&[CanvasAction::Group]).is_err());
    assert!(locked.apply(&[CanvasAction::Ungroup]).is_err());
    assert_eq!(locked.scene(), &scene);
    set(scene.elements[0].make_mut(), "groupIds", &42)?;
    let unknown = CanvasDocument::open(scene.clone())?;
    assert!(unknown.drawing().elements[0].locked);
    assert!(
        unknown
            .drawing()
            .warnings
            .iter()
            .any(|message| message.contains("groupIds"))
    );
    assert_eq!(unknown.scene(), &scene);
    Ok(())
}

#[test]
fn unreadable_membership_does_not_block_other_layers_or_rewrite_the_source() -> Result<()> {
    use super::CanvasLayerMove;
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0.),
        rectangle(200.),
        rectangle(400.),
    ])?;
    let ids = ids(&base);
    let mut scene = base.scene().clone();
    set(scene.elements[1].make_mut(), "groupIds", &42)?;
    let original = scene.elements[1].clone();
    let loaded = CanvasDocument::open(scene)?;
    assert!(loaded.drawing().elements[1].locked);
    let front = loaded.apply(&[
        CanvasAction::Select {
            ids: vec![ids[0].clone()],
        },
        CanvasAction::Layer {
            direction: CanvasLayerMove::Front,
        },
    ])?;
    assert_eq!(front.scene().elements[0], original);
    assert_eq!(front.drawing().elements[2].id, ids[0]);
    Ok(())
}

#[test]
fn invalid_group_names_stay_opaque_and_new_labels_inherit_existing_groups() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0.),
        rectangle(200.),
        CanvasAction::SelectAll,
        CanvasAction::Group,
    ])?;
    let labeled = base.apply(&[
        CanvasAction::Select {
            ids: vec![base.selection[0].clone()],
        },
        CanvasAction::Label {
            text: "Review".to_owned(),
        },
    ])?;
    assert_eq!(
        labeled.drawing().elements[1].group_ids,
        base.drawing().elements[0].group_ids
    );
    let split = labeled.apply(&[
        CanvasAction::SelectGroups {
            ids: vec![labeled.drawing().elements[1].id.clone()],
        },
        CanvasAction::Ungroup,
    ])?;
    assert!(
        split
            .drawing()
            .elements
            .iter()
            .all(|item| item.group_ids.is_empty())
    );
    for broken in ["", "  "] {
        let mut scene = base.scene().clone();
        set(scene.elements[0].make_mut(), "groupIds", &[broken])?;
        let loaded = CanvasDocument::open(scene.clone())?;
        assert!(loaded.drawing().elements[0].locked);
        assert!(loaded.drawing().elements[0].group_ids.is_empty());
        assert!(
            loaded
                .drawing()
                .warnings
                .iter()
                .any(|item| item.contains("groupIds"))
        );
        assert_eq!(loaded.scene(), &scene);
        let edited = loaded.apply(&[rectangle(400.)])?;
        assert_eq!(edited.drawing().warnings, loaded.drawing().warnings);
        assert!(edited.drawing().elements[0].locked);
        assert_eq!(
            edited.drawing().elements[1].group_ids,
            base.drawing().elements[1].group_ids
        );
        assert_eq!(edited.scene().elements[0], scene.elements[0]);
    }
    Ok(())
}

#[test]
fn area_selection_preserves_opaque_group_ids_and_skips_locked_owners() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0.),
        rectangle(200.),
        rectangle(400.),
        rectangle(600.),
        CanvasAction::Label {
            text: "Locked".into(),
        },
    ])?;
    let ids = ids(&base);
    let mut scene = base.scene().clone();
    for (i, group) in [" g ", "g", " g "].iter().enumerate() {
        set(scene.elements[i].make_mut(), "groupIds", &[*group])?;
    }
    set(scene.elements[3].make_mut(), "locked", &true)?;
    let doc = CanvasDocument::open(scene.clone())?;
    let first = CanvasRect::between([11., 3.], [85., 23.]);
    let area = |bounds, extend, individual| CanvasAction::SelectArea {
        bounds,
        extend,
        individual,
    };
    let expanded = doc.apply(&[area(first, false, false)])?;
    assert_eq!(expanded.selection, [ids[0].clone(), ids[2].clone()]);
    let single = expanded.apply(&[area(first, false, true)])?;
    assert_eq!(single.selection, ids[..1]);
    let more = single.apply(&[area(first.translated([200., 0.]), true, true)])?;
    assert_eq!(more.selection, ids[..2]);
    let all = more.apply(&[area(CanvasRect::between([0.; 2], [800., 80.]), true, true)])?;
    assert_eq!(all.selection, ids[..3]);
    assert_eq!(all.scene(), &scene);
    assert!(
        all.apply(&[area(
            CanvasRect {
                width: -1.,
                ..first
            },
            false,
            false
        )])
        .is_err()
    );
    assert!(
        doc.apply(&[CanvasAction::Select {
            ids: ids[4..].to_vec()
        }])
        .is_err()
    );
    Ok(())
}

#[test]
fn json_canvas_group_nodes_are_distinct_from_excalidraw_membership() -> Result<()> {
    let raw = include_str!("../../tests/fixtures/jsoncanvas/sample.canvas");
    let base = CanvasDocument::open(JsonCanvas::import(raw)?)?;
    let grouped = base.apply(&[CanvasAction::SelectAll, CanvasAction::Group])?;
    let error = JsonCanvas::export(&grouped, &HashMap::new(), false).unwrap_err();
    assert!(format!("{error:#}").contains("Excalidraw groups"));
    let approximate = JsonCanvas::export(&grouped, &HashMap::new(), true)?;
    let original = JsonCanvas::export(&base, &HashMap::new(), false)?;
    let split = grouped.apply(&[CanvasAction::Ungroup])?;
    assert_eq!(
        JsonCanvas::export(&split, &HashMap::new(), false)?,
        original
    );
    assert_eq!(approximate, original);
    Ok(())
}

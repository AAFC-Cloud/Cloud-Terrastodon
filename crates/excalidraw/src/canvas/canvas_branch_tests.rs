use super::CanvasAction;
use super::CanvasBranchCount;
use super::CanvasBranchDirection;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasHistoryAction;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasStore;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::slice;

fn parent(kind: CanvasElementKind) -> Result<CanvasDocument> {
    CanvasDocument::open(CanvasScene::blank()?)?.apply(&[CanvasAction::Shape {
        kind,
        bounds: CanvasRect::between([0., 0.], [100., 80.]),
    }])
}

fn branch(direction: CanvasBranchDirection, count: u16) -> CanvasAction {
    CanvasAction::Branch {
        direction,
        count: CanvasBranchCount::try_from(count).unwrap(),
    }
}

#[test]
fn branch_input_rejects_empty_rows_and_unsupported_sources() -> Result<()> {
    assert!(
        facet_json::from_str::<CanvasAction>(r#"{"op":"branch","direction":"down","count":0}"#)
            .is_err()
    );
    let seed = parent(CanvasElementKind::Ellipse)?;
    let action = branch(CanvasBranchDirection::Up, 2);
    let mut rotated = seed.scene().clone();
    set(rotated.elements[0].make_mut(), "angle", &0.4)?;
    let mut locked = seed.scene().clone();
    set(locked.elements[0].make_mut(), "locked", &true)?;
    for scene in [rotated, locked] {
        let mut doc = CanvasDocument::open(scene)?;
        doc.selection = seed.selection.clone();
        assert!(doc.apply(slice::from_ref(&action)).is_err());
        assert_eq!(doc.drawing().elements.len(), 1);
    }
    let multiple = seed.apply(&[
        branch(CanvasBranchDirection::Up, 1),
        CanvasAction::SelectAll,
    ])?;
    assert!(multiple.apply(&[action]).is_err());
    Ok(())
}

#[test]
fn cardinal_branches_use_opposing_ports_and_keep_their_links_after_a_move() -> Result<()> {
    use CanvasBranchDirection::*;
    for kind in [
        CanvasElementKind::Rectangle,
        CanvasElementKind::Ellipse,
        CanvasElementKind::Diamond,
    ] {
        let source = parent(kind)?;
        for (direction, corner, tip, port) in [
            (Left, [-200., 0.], [-6., 40.], [0., 0.5]),
            (Right, [200., 0.], [106., 40.], [1., 0.5]),
            (Up, [0., -180.], [50., -6.], [0.5, 0.]),
            (Down, [0., 180.], [50., 86.], [0.5, 1.]),
        ] {
            let next = source.apply(&[branch(direction, 1)])?;
            let child = next.selected().unwrap();
            assert_eq!(child.kind, kind);
            assert_eq!([child.bounds.x, child.bounds.y], corner);
            let arrow = &next.drawing().elements[2];
            assert_eq!(arrow.points.len(), 2);
            assert_eq!(arrow.points[0], tip);
            let start = arrow.bindings[0].as_ref().unwrap();
            let end = arrow.bindings[1].as_ref().unwrap();
            assert_eq!(start.element_id, source.selection[0]);
            assert_eq!(end.element_id, child.id);
            assert_eq!(start.fixed_point, Some(port));
            assert_eq!(end.fixed_point, Some(port.map(|v| 1. - v)));
            for row in &next.scene().elements[..2] {
                let links: Vec<SceneFields> = facet_json::from_str(row["boundElements"].as_str())?;
                assert_eq!(links.len(), 1);
                assert_eq!(string(&links[0], "id").as_ref(), Some(&arrow.id.0));
            }
            let moved = next.apply(&[CanvasAction::Move { delta: [4., 9.] }])?;
            let shifted = &moved.drawing().elements[2];
            assert_eq!(shifted.points[0], tip);
            assert_eq!(
                shifted.points[1],
                [arrow.points[1][0] + 4., arrow.points[1][1] + 9.]
            );
        }
    }
    Ok(())
}

#[test]
fn repeated_branches_avoid_siblings_reached_through_the_parent() -> Result<()> {
    let root = parent(CanvasElementKind::Rectangle)?;
    let node = root.selected().unwrap().id.clone();
    let row = root.apply(&[branch(CanvasBranchDirection::Down, 3)])?;
    assert_eq!(row.drawing().elements.len(), 7);
    assert_eq!(row.selection[0], row.drawing().elements[1].id);
    for (index, x) in [-200., 0., 200.].into_iter().enumerate() {
        let child = &row.drawing().elements[2 * index + 1];
        assert_eq!([child.bounds.x, child.bounds.y], [x, 180.]);
        let arrow = &row.drawing().elements[2 * index + 2];
        assert_eq!(arrow.points.len(), if index == 1 { 2 } else { 4 });
        assert!(!arrow.fixed_route);
        for line in arrow.points.windows(2) {
            assert!(line[0][0] == line[1][0] || line[0][1] == line[1][1]);
        }
    }
    let right = row.apply(&[branch(CanvasBranchDirection::Right, 1)])?;
    let bounds = right.selected().unwrap().bounds;
    assert_eq!([bounds.x, bounds.y], [0., 360.]);
    let extra = row.apply(&[
        CanvasAction::Select { ids: vec![node] },
        branch(CanvasBranchDirection::Down, 1),
    ])?;
    assert_eq!(extra.selected().unwrap().bounds.x, 400.);
    assert_eq!(row.drawing().elements[3].bounds.x, 0.);
    Ok(())
}

#[test]
fn one_branch_copies_style_without_inheriting_the_label_or_private_fields() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let styled = parent(CanvasElementKind::Rectangle)?.apply(&[
        CanvasAction::Label {
            text: "Plan".into(),
        },
        CanvasAction::Style {
            stroke: Some("#21428d".into()),
            fill: Some("#b2f2bb".into()),
            weight: Some(3.),
            pattern: None,
            rounded: Some(false),
            opacity: Some(72u8.try_into()?),
        },
    ])?;
    let mut scene = styled.scene().clone();
    set(
        scene.elements[0].make_mut(),
        "customData",
        &"private source extension",
    )?;
    set(
        scene.elements[0].make_mut(),
        "link",
        &"https://example.invalid/",
    )?;
    let mut doc = CanvasDocument::open(scene)?;
    doc.viewport.size = [180., 130.];
    doc.viewport.center = [50., 40.];
    doc.viewport.zoom = 1.;
    let drawing = store.save_copy("Branches".parse()?, &doc)?;
    let child: CanvasAction = facet_json::from_str(r#"{"op":"branch","direction":"right"}"#)?;
    let created = store.apply(
        &drawing,
        &[
            CanvasAction::Select {
                ids: styled.selection.clone(),
            },
            child,
        ],
    )?;
    let added = &created.document;
    let node = added.selected().unwrap();
    let source = &added.drawing().elements[0];
    assert_eq!(added.drawing().elements.len(), 4);
    assert_eq!(node.stroke, source.stroke);
    assert_eq!(node.fill, source.fill);
    assert_eq!(node.weight, source.weight);
    assert_eq!(node.rounded, source.rounded);
    assert_eq!(node.opacity, source.opacity);
    assert!(added.drawing().label_for(&node.id).is_none());
    assert!(added.drawing().label_for(&source.id).is_some());
    assert_eq!(added.find_text("Plan").len(), 1);
    assert!(added.viewport.bounds().contains(node.bounds.center()));
    assert!(added.viewport.bounds().contains(source.bounds.center()));
    assert!(added.viewport.zoom <= doc.viewport.zoom);
    let arrow = &added.drawing().elements[3];
    assert_eq!(arrow.stroke, node.stroke);
    assert_eq!(arrow.opacity, node.opacity);
    for row in &added.scene().elements[2..] {
        assert!(!row.contains_key("customData"));
        assert_ne!(
            string(row, "link").as_deref(),
            Some("https://example.invalid/")
        );
    }
    let wire = added.scene().excalidraw_json(&store.assets())?;
    let reopened = CanvasDocument::open(CanvasScene::import_excalidraw(&wire, &store.assets())?)?;
    assert_eq!(reopened.drawing(), added.drawing());
    let undone = store.change_history(&created, CanvasHistoryAction::Undo)?;
    assert_eq!(undone.document.scene(), doc.scene());
    let redone = store.change_history(&undone, CanvasHistoryAction::Redo)?;
    assert_eq!(redone.document.scene(), added.scene());
    Ok(())
}

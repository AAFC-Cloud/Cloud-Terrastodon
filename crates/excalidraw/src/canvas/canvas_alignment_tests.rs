use super::CanvasAction;
use super::CanvasAlignment;
use super::CanvasDistribution;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasRect;
use super::CanvasScene;
use super::JsonCanvas;
use crate::interactive_scene_fields::set;
use eyre::Result;
use std::collections::HashMap;

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> CanvasAction {
    CanvasAction::Shape {
        kind: CanvasElementKind::Rectangle,
        bounds: CanvasRect {
            x,
            y,
            width,
            height,
        },
    }
}

fn align(direction: CanvasAlignment) -> CanvasAction {
    CanvasAction::Align { direction }
}

#[test]
fn alignment_uses_geometry_preserves_the_other_axis_and_is_idempotent() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(50., 40., 90., 60.),
        rectangle(300., 200., 146., 100.),
        CanvasAction::SelectAll,
    ])?;
    for (direction, first, second) in [
        (CanvasAlignment::Left, [50., 40.], [50., 200.]),
        (CanvasAlignment::HorizontalCenter, [203., 40.], [175., 200.]),
        (CanvasAlignment::Right, [356., 40.], [300., 200.]),
        (CanvasAlignment::Top, [50., 40.], [300., 40.]),
        (CanvasAlignment::VerticalCenter, [50., 140.], [300., 120.]),
        (CanvasAlignment::Bottom, [50., 240.], [300., 200.]),
    ] {
        let aligned = base.apply(&[align(direction)])?;
        assert_eq!(aligned.selection, base.selection);
        for (i, expected) in [first, second].into_iter().enumerate() {
            let before = base.drawing().elements[i].bounds;
            let after = aligned.drawing().elements[i].bounds;
            assert_eq!([after.x, after.y], expected, "{direction:?}");
            assert_eq!([after.width, after.height], [before.width, before.height]);
            if before == after {
                assert_eq!(base.scene().elements[i], aligned.scene().elements[i]);
            }
        }
        assert!(aligned.apply(&[align(direction)])?.same_content(&aligned));
    }
    Ok(())
}

#[test]
fn aligning_a_single_group_keeps_inner_groups_together() -> Result<()> {
    let nested = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0., 60., 100., 80.),
        rectangle(200., 100., 100., 80.),
        CanvasAction::SelectAll,
        CanvasAction::Group,
        rectangle(400., 180., 100., 80.),
        CanvasAction::SelectAll,
        CanvasAction::Group,
    ])?;
    assert!(nested.can_align());
    let aligned = nested.apply(&[align(CanvasAlignment::Bottom)])?;
    let items = &aligned.drawing().elements;
    assert_eq!(items[0].bounds.y, 140.);
    assert_eq!(items[1].bounds.y, 180.);
    assert_eq!(items[2].bounds.y, 180.);
    assert_eq!(items[0].group_ids.len(), 2);
    assert_eq!(items[0].group_ids, items[1].group_ids);
    assert_eq!(items[0].group_ids[1..], items[2].group_ids);
    let partial = nested.apply(&[CanvasAction::Select {
        ids: vec![items[0].id.clone(), items[2].id.clone()],
    }])?;
    assert!(!partial.can_align());
    assert!(partial.apply(&[align(CanvasAlignment::Top)]).is_err());
    let separate = nested.apply(&[CanvasAction::Ungroup, align(CanvasAlignment::Bottom)])?;
    for (a, b) in separate.drawing().elements.iter().zip(items) {
        assert_eq!(a.bounds, b.bounds);
    }
    Ok(())
}

#[test]
fn aligning_shapes_moves_labels_and_bound_tips_without_detaching_bends() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0., 80., 100., 80.),
        CanvasAction::Label {
            text: "Open".into(),
        },
        rectangle(320., 180., 120., 80.),
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[101., 120.], [160., 30.], [319., 220.]],
            curved: true,
            bind: true,
        },
        CanvasAction::SelectAll,
    ])?;
    let before = &base.drawing().elements;
    assert!(before[3].bindings.iter().all(Option::is_some));
    let aligned = base.apply(&[align(CanvasAlignment::Bottom)])?;
    let after = &aligned.drawing().elements;
    assert_eq!(after[0].bounds.y, 180.);
    assert_eq!(after[1].bounds, before[1].bounds.translated([0., 100.]));
    assert_eq!(after[2], before[2]);
    assert_eq!(after[3].bindings, before[3].bindings);
    assert_eq!(after[3].points[1..], before[3].points[1..]);
    assert_eq!(after[3].points[0][1], before[3].points[0][1] + 100.);

    let mut fixed = base.scene().clone();
    set(fixed.elements[3].make_mut(), "elbowed", &true)?;
    let rigid = CanvasDocument::open(fixed.clone())?.apply(&[CanvasAction::SelectAll])?;
    let failure = rigid.apply(&[align(CanvasAlignment::Bottom)]).unwrap_err();
    assert!(failure.to_string().contains("fixed or rotated route"));
    assert_eq!(rigid.scene(), &fixed);
    let carried = rigid.apply(&[
        CanvasAction::Group,
        rectangle(650., 300., 120., 80.),
        CanvasAction::SelectAll,
        align(CanvasAlignment::Bottom),
    ])?;
    let arrow = &carried.drawing().elements[3];
    for (new, old) in arrow.points.iter().zip(&before[3].points) {
        assert_eq!(*new, [old[0], old[1] + 120.]);
    }
    assert_eq!(arrow.bindings, before[3].bindings);
    Ok(())
}

#[test]
fn locked_bindings_reject_dependent_edits_atomically() -> Result<()> {
    let built = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0., 0., 100., 80.),
        rectangle(200., 180., 100., 80.),
        rectangle(600., 520., 100., 80.),
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[301., 220.], [410., 100.], [491., 220.]],
            curved: true,
            bind: true,
        },
    ])?;
    let items = &built.drawing().elements;
    assert!(items[3].bindings[0].is_some());
    let only = |i: usize| CanvasAction::Select {
        ids: vec![items[i].id.clone()],
    };
    let shift = CanvasAction::Move { delta: [15., 10.] };
    let remove = CanvasAction::Delete;
    for malformed in [false, true] {
        let mut scene = built.scene().clone();
        if malformed {
            set(scene.elements[3].make_mut(), "groupIds", &42)?;
        } else {
            set(scene.elements[3].make_mut(), "locked", &true)?;
        }
        let base = CanvasDocument::open(scene.clone())?;
        assert!(base.drawing().elements[3].locked);
        for (select, edit) in [
            (CanvasAction::SelectAll, align(CanvasAlignment::Left)),
            (
                CanvasAction::SelectAll,
                CanvasAction::Distribute {
                    direction: CanvasDistribution::Vertical,
                },
            ),
            (only(1), shift.clone()),
            (
                only(1),
                CanvasAction::Resize {
                    bounds: items[1].bounds.translated([30., 5.]),
                },
            ),
            (only(1), remove.clone()),
        ] {
            let error = base
                .apply(&[only(0), shift.clone(), select, edit.clone()])
                .err()
                .ok_or_else(|| eyre::eyre!("Allowed {edit:?} to rewrite a locked arrow"))?;
            assert!(error.to_string().contains("locked"), "{edit:?}: {error:#}");
            assert_eq!(base.scene(), &scene);
        }
        let free = base.apply(&[only(0), shift.clone(), remove.clone()])?;
        assert_eq!(free.scene().elements[3], scene.elements[3]);
        let stationary = base.apply(&[only(1), CanvasAction::Move { delta: [0., 0.] }])?;
        assert_eq!(stationary.scene().elements[3], scene.elements[3]);
    }

    // Removing an arrow must not rewrite a locked owner's reciprocal list.
    let mut scene = built.scene().clone();
    set(scene.elements[1].make_mut(), "locked", &true)?;
    let target_locked = CanvasDocument::open(scene.clone())?;
    for edit in [remove, shift] {
        let error = target_locked
            .apply(&[only(3), edit])
            .err()
            .ok_or_else(|| eyre::eyre!("Allowed a locked connection to change"))?;
        assert!(error.to_string().contains("locked"), "{error:#}");
        assert_eq!(target_locked.scene(), &scene);
    }
    Ok(())
}

#[test]
fn locked_json_edge_rejects_detaching_or_deleting_either_endpoint() -> Result<()> {
    let mut sample: JsonCanvas = facet_json::from_str(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?;
    let mut second = sample.edges[0].clone();
    second.id.0.push_str("-second");
    sample.edges.push(second);
    let mut scene = JsonCanvas::import(&facet_json::to_string(&sample)?)?;
    let edge_index = sample.nodes.len();
    for fields in &mut scene.elements[edge_index..] {
        set(fields.make_mut(), "locked", &true)?;
    }
    let doc = CanvasDocument::open(scene.clone())?;
    let items = &doc.drawing().elements;
    assert!(items[edge_index].json_edge && items[edge_index].locked);
    for i in [2, 3] {
        for edit in [
            CanvasAction::Move { delta: [10., 0.] },
            CanvasAction::Delete,
        ] {
            let selected = CanvasAction::Select {
                ids: vec![items[i].id.clone()],
            };
            let error = doc
                .apply(&[selected, edit])
                .err()
                .ok_or_else(|| eyre::eyre!("Allowed a locked connection to change"))?;
            let message = error.to_string();
            assert!(message.contains("locked"), "{message}");
            assert!(message.contains(&items[edge_index].id.0), "{message}");
            assert!(!message.contains(&items[edge_index + 1].id.0), "{message}");
            assert_eq!(doc.scene(), &scene);
        }
    }
    let free = doc.apply(&[
        CanvasAction::Select {
            ids: vec![items[0].id.clone()],
        },
        CanvasAction::Move { delta: [0., 50.] },
    ])?;
    assert_eq!(
        free.scene().elements[edge_index],
        scene.elements[edge_index]
    );
    Ok(())
}

#[test]
fn selected_single_ended_arrows_move_as_part_of_their_owner() -> Result<()> {
    for reverse in [false, true] {
        let mut points = vec![[301., 140.], [350., 140.], [350., 30.]];
        if reverse {
            points.reverse();
        }
        let drawing = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            rectangle(200., 100., 100., 80.),
            CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points,
                curved: false,
                bind: true,
            },
            CanvasAction::SelectAll,
            CanvasAction::Group,
            rectangle(0., 330., 100., 80.),
            rectangle(600., 330., 100., 80.),
        ])?;
        for fixed in [false, true] {
            let mut scene = drawing.scene().clone();
            set(scene.elements[1].make_mut(), "elbowed", &fixed)?;
            let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
            let before = &doc.drawing().elements;
            let arrow = &before[1];
            assert!(arrow.bindings[usize::from(reverse)].is_some());
            assert!(arrow.bindings[usize::from(!reverse)].is_none());
            for (action, offset) in [
                (align(CanvasAlignment::Right), 350.),
                (
                    CanvasAction::Distribute {
                        direction: CanvasDistribution::Horizontal,
                    },
                    75.,
                ),
            ] {
                let moved = doc.apply(std::slice::from_ref(&action))?;
                let after = &moved.drawing().elements;
                assert_eq!(after[0].bounds, before[0].bounds.translated([offset, 0.]));
                assert_eq!(after[1].bindings, arrow.bindings);
                assert_eq!(after[1].group_ids, arrow.group_ids);
                assert_eq!(after[1].points.len(), arrow.points.len());
                for (new, old) in after[1].points.iter().zip(&arrow.points) {
                    assert_eq!(*new, [old[0] + offset, old[1]]);
                }
                assert!(moved.apply(&[action])?.same_content(&moved));
            }
        }
    }
    Ok(())
}

#[test]
fn a_dependent_arrow_does_not_hide_the_layout_of_a_single_group() -> Result<()> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0., 0., 100., 80.),
        rectangle(200., 0., 100., 80.),
        rectangle(600., 0., 100., 80.),
        CanvasAction::SelectAll,
        CanvasAction::Group,
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[101., 40.], [199., 40.]],
            curved: false,
            bind: true,
        },
        CanvasAction::SelectAll,
    ])?;
    let before = &doc.drawing().elements[3];
    assert!(before.bindings.iter().all(Option::is_some));
    assert!(doc.grouping().can_group());
    assert!(doc.can_align() && doc.can_distribute());
    let moved = doc.apply(&[CanvasAction::Distribute {
        direction: CanvasDistribution::Horizontal,
    }])?;
    let items = &moved.drawing().elements;
    assert_eq!(items[1].bounds.x, 300.);
    assert_eq!(items[3].bindings, before.bindings);
    assert_eq!(items[3].points[0], before.points[0]);
    assert_eq!(items[3].points[1][0], before.points[1][0] + 100.);
    Ok(())
}

#[test]
fn rotated_ellipses_and_diamonds_ignore_stroke_and_empty_corners() -> Result<()> {
    for (kind, half_width) in [
        (CanvasElementKind::Ellipse, 60_f64.hypot(40.) / 2_f64.sqrt()),
        (CanvasElementKind::Diamond, 60. / 2_f64.sqrt()),
        (CanvasElementKind::Rectangle, 100. / 2_f64.sqrt()),
    ] {
        let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Shape {
                kind,
                bounds: CanvasRect::between([20., 30.], [140., 110.]),
            },
            rectangle(300., 240., 90., 60.),
        ])?;
        let mut scene = base.scene().clone();
        set(
            scene.elements[0].make_mut(),
            "angle",
            &std::f64::consts::FRAC_PI_4,
        )?;
        set(scene.elements[0].make_mut(), "strokeWidth", &12.)?;
        let aligned = CanvasDocument::open(scene)?
            .apply(&[CanvasAction::SelectAll, align(CanvasAlignment::Left)])?;
        let left = aligned.drawing().elements[1].bounds.x;
        assert!((left - (80. - half_width)).abs() < 1e-9, "{kind:?} {left}");
    }
    Ok(())
}

#[test]
fn distributing_uneven_groups_preserves_paint_order_and_bound_endpoints() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(100., 10., 25., 80.),
        rectangle(145., 30., 25., 80.),
        CanvasAction::SelectAll,
        CanvasAction::Group,
        rectangle(310., 40., 70., 80.),
        rectangle(10., 14., 50., 80.),
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[61., 54.], [72., 130.], [99., 50.]],
            curved: true,
            bind: true,
        },
        CanvasAction::SelectAll,
        CanvasAction::Group,
    ])?;
    let before = &base.drawing().elements;
    assert!(before[4].bindings.iter().all(Option::is_some));
    assert!(base.can_distribute());
    let action = CanvasAction::Distribute {
        direction: CanvasDistribution::Horizontal,
    };
    let placed = base.apply(std::slice::from_ref(&action))?;
    let after = &placed.drawing().elements;
    assert_eq!(placed.selection, base.selection);
    for i in 0..2 {
        assert_eq!(after[i].id, before[i].id);
        assert_eq!(after[i].bounds, before[i].bounds.translated([50., 0.]));
        assert_eq!(after[i].group_ids, before[i].group_ids);
    }
    assert_eq!(after[2..4], before[2..4]);
    assert_eq!(after[4].bindings, before[4].bindings);
    assert_eq!(after[4].points[..2], before[4].points[..2]);
    assert_eq!(after[4].points[2][0] - before[4].points[2][0], 50.);
    assert!(placed.apply(&[action])?.same_content(&placed));
    Ok(())
}

#[test]
fn overlapping_shapes_use_outer_centers_even_if_they_are_nested() -> Result<()> {
    // One very tall box supplies both outer edges. Preserve the span of
    // centers so the smaller shapes don't collapse onto its midpoint.
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(8., 0., 60., 240.),
        rectangle(25., 40., 70., 20.),
        rectangle(14., 200., 40., 40.),
        CanvasAction::SelectAll,
    ])?;
    let action = CanvasAction::Distribute {
        direction: CanvasDistribution::Vertical,
    };
    let two = base.apply(&[CanvasAction::Select {
        ids: base.selection[1..].to_vec(),
    }])?;
    assert!(!two.can_distribute());
    assert!(two.apply(std::slice::from_ref(&action)).is_err());
    let placed = base.apply(std::slice::from_ref(&action))?;
    let items = &placed.drawing().elements;
    assert_eq!(items[0].bounds.center(), [38., 135.]);
    assert_eq!(items[1..], base.drawing().elements[1..]);
    assert!(placed.apply(&[action])?.same_content(&placed));
    Ok(())
}

#[test]
fn distributing_json_canvas_nodes_snaps_once_without_losing_their_data() -> Result<()> {
    let base = CanvasDocument::open(JsonCanvas::import(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?)?;
    let ids = [0, 2, 3].map(|i| base.drawing().elements[i].id.clone());
    let action = CanvasAction::Distribute {
        direction: CanvasDistribution::Horizontal,
    };
    let placed = base.apply(&[CanvasAction::Select { ids: ids.to_vec() }, action.clone()])?;
    assert_eq!(placed.drawing().elements[0].bounds.x, -308.);
    assert_eq!(placed.drawing().elements[1..], base.drawing().elements[1..]);
    let json = JsonCanvas::export(&placed, &HashMap::new(), false)?;
    let reopened = CanvasDocument::open(JsonCanvas::import(&json)?)?;
    assert_eq!(reopened.drawing().elements, placed.drawing().elements);
    assert!(placed.apply(&[action])?.same_content(&placed));
    Ok(())
}

#[test]
fn centering_mixed_odd_and_even_nodes_does_not_require_a_second_edit() -> Result<()> {
    let sample = JsonCanvas::import(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?;
    for origin in [10, -112] {
        let mut scene = sample.clone();
        for (i, fields) in scene.elements[..2].iter_mut().enumerate() {
            let fields = fields.make_mut();
            let offset = i32::from(i != 0);
            for key in ["x", "y"] {
                set(fields, key, &(origin + offset))?;
            }
            for key in ["width", "height"] {
                set(fields, key, &(100 + offset))?;
            }
        }
        let doc = CanvasDocument::open(scene)?;
        let ids = doc.drawing().elements[..2]
            .iter()
            .map(|e| e.id.clone())
            .collect();
        let selected = doc.apply(&[CanvasAction::Select { ids }])?;
        for (axis, direction) in [
            CanvasAlignment::HorizontalCenter,
            CanvasAlignment::VerticalCenter,
        ]
        .into_iter()
        .enumerate()
        {
            let action = align(direction);
            let moved = selected.apply(std::slice::from_ref(&action))?;
            let elements = &moved.drawing().elements;
            let center = |i: usize| elements[i].bounds.center()[axis];
            assert_eq!((center(0) - center(1)).abs(), 0.5);
            assert!(
                moved.apply(&[action])?.same_content(&moved),
                "{origin} {direction:?}"
            );
            let json = JsonCanvas::export(&moved, &HashMap::new(), false)?;
            let reopened = CanvasDocument::open(JsonCanvas::import(&json)?)?;
            assert_eq!(reopened.drawing().elements, elements.as_slice());
        }
    }
    Ok(())
}

#[test]
fn repeated_spacing_ignores_arithmetic_residue_without_snapping_real_edits() -> Result<()> {
    let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        rectangle(0.1, 0., 10.2, 40.),
        rectangle(115.5, 0., 10., 40.),
        rectangle(129.2, 0., 10.2, 40.),
        rectangle(152.6, 0., 10.2, 40.),
        CanvasAction::SelectAll,
    ])?;
    let spread = CanvasAction::Distribute {
        direction: CanvasDistribution::Horizontal,
    };
    let first = base.apply(std::slice::from_ref(&spread))?;
    let second = first.apply(std::slice::from_ref(&spread))?;
    assert!(first.same_content(&second));
    let id = first.drawing().elements[1].id.clone();
    let perturbed = first.apply(&[
        CanvasAction::Select {
            ids: vec![id.clone()],
        },
        CanvasAction::Move {
            delta: [0.000_01, 0.],
        },
        CanvasAction::SelectAll,
    ])?;
    assert!(!first.same_content(&perturbed));
    let restored = perturbed.apply(&[spread])?;
    assert!((restored.drawing().element(&id).unwrap().bounds.x - 51.).abs() < 1e-10);
    Ok(())
}

#[test]
fn rotated_path_layout_uses_the_rendered_line_instead_of_empty_corners() -> Result<()> {
    for curved in [false, true] {
        let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            rectangle(0., 0., 50., 90.),
            CanvasAction::Path {
                kind: CanvasElementKind::Line,
                points: vec![[200., 40.], [260., 115.], [300., 140.]],
                curved,
                bind: false,
            },
        ])?;
        let mut scene = doc.scene().clone();
        set(
            scene.elements[1].make_mut(),
            "angle",
            &std::f64::consts::FRAC_PI_4,
        )?;
        let action = align(CanvasAlignment::Left);
        let placed =
            CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll, action.clone()])?;
        let line = &placed.drawing().elements[1];
        let left = line
            .path()
            .iter()
            .map(|p| line.rotate(*p, false)[0])
            .fold(f64::INFINITY, f64::min);
        assert!(left.abs() < 1e-10, "rendered path starts at x={left}");
        assert!(placed.apply(&[action])?.same_content(&placed));
    }
    Ok(())
}

fn mixed_layout_selection(origin: f64, size: f64) -> Result<CanvasDocument> {
    let mut scene = JsonCanvas::import(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?;
    for key in ["x", "y"] {
        set(scene.elements[0].make_mut(), key, &1)?;
    }
    for key in ["width", "height"] {
        set(scene.elements[0].make_mut(), key, &100)?;
    }
    let doc = CanvasDocument::open(scene)?.apply(&[rectangle(origin, origin, size, size)])?;
    doc.apply(&[CanvasAction::Select {
        ids: vec![
            doc.selected().unwrap().id.clone(),
            doc.drawing().elements[0].id.clone(),
        ],
    }])
}

#[test]
fn mixed_centers_align_exactly_on_the_first_press() -> Result<()> {
    // The last two rectangles start within half a unit on either side
    // of the node's center. Both can align without moving the node.
    for (origin, size) in [(0., 100.3), (0.4, 100.4), (1.2, 100.4)] {
        let selected = mixed_layout_selection(origin, size)?;
        let native = selected.drawing().elements.last().unwrap();
        let json = &selected.drawing().elements[0];
        for (axis, direction) in [
            CanvasAlignment::HorizontalCenter,
            CanvasAlignment::VerticalCenter,
        ]
        .into_iter()
        .enumerate()
        {
            let action = align(direction);
            let first = selected.apply(std::slice::from_ref(&action))?;
            let moved = first.drawing().element(&native.id).unwrap().bounds;
            let node = first.drawing().element(&json.id).unwrap().bounds;
            assert_eq!(node, json.bounds);
            assert!(
                (moved.center()[axis] - node.center()[axis]).abs() < 1e-10,
                "{direction:?}, origin {origin}"
            );
            assert_eq!(moved.center()[1 - axis], native.bounds.center()[1 - axis]);
            assert!(
                first.apply(&[action])?.same_content(&first),
                "{direction:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn mixed_node_and_shape_edges_align_to_a_reachable_position() -> Result<()> {
    let selected = mixed_layout_selection(0.2, 101.6)?;
    let native = selected.drawing().elements.last().unwrap();
    let json = &selected.drawing().elements[0];
    for direction in [
        CanvasAlignment::Left,
        CanvasAlignment::Top,
        CanvasAlignment::Right,
        CanvasAlignment::Bottom,
    ] {
        let action = align(direction);
        let first = selected.apply(std::slice::from_ref(&action))?;
        assert!(
            first.apply(&[action])?.same_content(&first),
            "{direction:?}"
        );
        let a = first.drawing().element(&native.id).unwrap().bounds;
        let b = first.drawing().element(&json.id).unwrap().bounds;
        let edges = |r: CanvasRect| match direction {
            CanvasAlignment::Left => r.x,
            CanvasAlignment::Top => r.y,
            CanvasAlignment::Right => r.end()[0],
            CanvasAlignment::Bottom => r.end()[1],
            _ => unreachable!(),
        };
        assert!((edges(a) - edges(b)).abs() < 1e-10, "{direction:?}");
    }
    Ok(())
}

#[test]
fn json_canvas_half_pixel_ties_are_stable_and_connections_follow() -> Result<()> {
    let base = CanvasDocument::open(JsonCanvas::import(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?)?;
    let before = &base.drawing().elements;
    let edge = before.iter().find(|e| e.json_edge).unwrap();
    let align_center = align(CanvasAlignment::HorizontalCenter);
    let aligned = base.apply(&[
        CanvasAction::Select {
            ids: vec![before[0].id.clone(), before[2].id.clone()],
        },
        align_center.clone(),
    ])?;
    assert_eq!(aligned.drawing().elements[2].bounds.x, -104.);
    let attached = aligned.drawing().element(&edge.id).unwrap();
    assert_eq!(attached.points[0][0] - edge.points[0][0], 176.);
    assert_eq!(attached.points.last(), edge.points.last());
    assert!(aligned.apply(&[align_center])?.same_content(&aligned));
    let json = JsonCanvas::export(&aligned, &HashMap::new(), false)?;
    let reopened = CanvasDocument::open(JsonCanvas::import(&json)?)?;
    assert_eq!(
        reopened.drawing().elements[2].bounds,
        aligned.drawing().elements[2].bounds
    );
    Ok(())
}

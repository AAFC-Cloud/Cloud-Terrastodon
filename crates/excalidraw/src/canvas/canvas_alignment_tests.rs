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
    set(&mut fixed.elements[3], "elbowed", &true)?;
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
            &mut scene.elements[0],
            "angle",
            &std::f64::consts::FRAC_PI_4,
        )?;
        set(&mut scene.elements[0], "strokeWidth", &12.)?;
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

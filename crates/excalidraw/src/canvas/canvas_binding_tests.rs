use super::CanvasAction;
use super::CanvasBindingMode;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasStore;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::ptr;
use std::slice::from_ref;

fn diagram() -> Result<CanvasDocument> {
    // Exercise exactly the same tagged actions accepted by CLI apply.
    let actions: Vec<CanvasAction> = facet_json::from_str(
        r#"[
        {"op":"shape","kind":"rectangle","bounds":{"x":0,"y":0,"width":100,"height":80}},
        {"op":"shape","kind":"ellipse","bounds":{"x":300,"y":0,"width":100,"height":80}},
        {"op":"path","kind":"arrow","points":[[100,39],[180,-30],[302,41]],"bind":true,"curved":true}
    ]"#,
    )?;
    CanvasDocument::open(CanvasScene::blank()?)?.apply(&actions)
}

fn select(doc: &CanvasDocument, i: usize) -> CanvasAction {
    CanvasAction::Select {
        ids: vec![doc.drawing().elements[i].id.clone()],
    }
}

fn backrefs(doc: &CanvasDocument, i: usize) -> Result<Vec<ExcalidrawElementId>> {
    let fields = &doc.scene().elements[i];
    let Some(raw) = fields.get("boundElements") else {
        return Ok(vec![]);
    };
    let refs = facet_json::from_str::<Option<Vec<SceneFields>>>(raw.as_str())?.unwrap_or_default();
    Ok(refs
        .iter()
        .filter(|entry| string(entry, "type").as_deref() == Some("arrow"))
        .filter_map(|entry| string(entry, "id").map(ExcalidrawElementId))
        .collect())
}

#[test]
fn bends_preserve_attached_endpoints_label_and_foreign_metadata() -> Result<()> {
    use crate::interactive_scene_fields::set;
    let mut source = diagram()?.scene().clone();
    set(source.elements[2].make_mut(), "vendorBendStyle", &"wave")?;
    let doc = CanvasDocument::open(source)?;
    let doc = doc.apply(&[
        select(&doc, 2),
        CanvasAction::Label {
            text: "notify".into(),
        },
    ])?;
    let arrow = doc.selected().unwrap();
    let label = doc.drawing().label_for(&arrow.id).unwrap();
    let inserted = doc.apply(&[CanvasAction::InsertPoint {
        index: 2,
        at: [221., -164.],
    }])?;
    let after = inserted.selected().unwrap();
    assert_eq!(after.id, arrow.id);
    assert_eq!(after.bindings, arrow.bindings);
    assert_eq!(
        after.points,
        [[106., 40.], [180., -30.], [221., -164.], [294., 40.]]
    );
    assert_eq!(
        string(&inserted.scene().elements[2], "vendorBendStyle").as_deref(),
        Some("wave")
    );
    for i in 0..2 {
        assert_eq!(backrefs(&inserted, i)?, from_ref(&arrow.id));
    }
    let moved = inserted.drawing().label_for(&arrow.id).unwrap();
    assert_eq!(moved.id, label.id);
    assert_eq!(moved.text, label.text);
    assert_ne!(moved.bounds, label.bounds);
    assert!(after.hit(moved.bounds.center(), 1e-6));
    let temp = tempfile::tempdir()?;
    let assets = CanvasStore::new(temp.path().to_owned()).assets();
    let portable = inserted.scene().excalidraw_json(&assets)?;
    let reopened = CanvasDocument::open(CanvasScene::import_excalidraw(&portable, &assets)?)?;
    let restored =
        reopened.apply(&[select(&reopened, 2), CanvasAction::RemovePoint { index: 2 }])?;
    assert_eq!(restored.selected(), Some(arrow));
    assert_eq!(
        restored.drawing().label_for(&arrow.id).unwrap().bounds,
        label.bounds
    );
    Ok(())
}

#[test]
fn curved_handles_are_halfway_along_each_rendered_segment() -> Result<()> {
    let doc = diagram()?;
    let arrow = doc.selected().unwrap();
    let handles = arrow.bend_handles(40.).collect::<Vec<_>>();
    assert_eq!(handles.len(), 2);
    let path = arrow.path();
    let mut start = 0;
    for (index, at) in handles {
        assert!(arrow.hit(at, 1e-6));
        let end = path.iter().position(|p| *p == arrow.points[index]).unwrap();
        let dist = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let chord_mid: [f64; 2] =
            std::array::from_fn(|axis| (path[start][axis] + path[end][axis]) * 0.5);
        assert!(dist(at, chord_mid) > 1.);
        let spans = &path[start..=end];
        let total: f64 = spans.windows(2).map(|p| dist(p[0], p[1])).sum();
        let mut before = 0.;
        let mut halfway = false;
        for pair in spans.windows(2) {
            let len = dist(pair[0], pair[1]);
            if (dist(pair[0], at) + dist(at, pair[1]) - len).abs() < 1e-8 {
                halfway = (before + dist(pair[0], at) - total * 0.5).abs() < 1e-8;
                break;
            }
            before += len;
        }
        assert!(halfway);
        start = end;
    }
    assert_eq!(
        arrow
            .bend_handles(120.)
            .map(|(index, _)| index)
            .collect::<Vec<_>>(),
        [2]
    );
    Ok(())
}

#[test]
#[allow(
    clippy::disallowed_types,
    reason = "Exercise a retained wire field with exact JSON whitespace across edits."
)]
fn ordinary_paths_remain_editable_with_an_empty_segment_list() -> Result<()> {
    use facet_json::RawJson;

    for empty in ["[]", " \n[ \t\r\n ] \t"] {
        let mut scene = diagram()?.scene().clone();
        let record = scene.elements[2].make_mut();
        record.insert("fixedSegments".into(), RawJson::new(empty));
        let doc = CanvasDocument::open(scene)?;
        let path = &doc.drawing().elements[2];
        assert!(!path.fixed_route);
        let (index, at) = path.bend_handles(0.).next().unwrap();
        let moved = [at[0], at[1] - 64.];
        let changed = doc.apply(&[
            select(&doc, 2),
            CanvasAction::InsertPoint { index, at },
            CanvasAction::SetPoint {
                index,
                at: moved,
                bind: false,
            },
        ])?;
        assert_eq!(changed.selected().unwrap().points[index], moved);
        let back = changed.apply(&[CanvasAction::RemovePoint { index }])?;
        assert_eq!(back.selected(), Some(path));
        assert_eq!(back.scene().elements[2]["fixedSegments"].as_str(), empty);
    }
    Ok(())
}

// Local geometry and fixed segment from upstream packages/element/tests/
// elbowArrow.test.tsx, "connects elements with a single corner ...".
#[derive(facet::Facet)]
struct FixedSegment {
    index: usize,
    start: [f64; 2],
    end: [f64; 2],
}

fn elbow_fixture() -> Result<CanvasScene> {
    Ok(CanvasDocument::open(CanvasScene::blank()?)?
        .apply(&[CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![
                [0., 0.],
                [44., 0.],
                [44., -20.],
                [195., -20.],
                [195., 14.15],
            ],
            curved: false,
            bind: false,
        }])?
        .scene()
        .clone())
}

fn fixed_segment() -> FixedSegment {
    FixedSegment {
        index: 3,
        start: [44., -20.],
        end: [195., -20.],
    }
}

#[test]
fn moving_boxes_preserves_local_elbow_geometry_and_segment_constraints() -> Result<()> {
    use crate::interactive_scene_fields::set;
    let points = CanvasDocument::open(elbow_fixture()?)?.drawing().elements[0]
        .points
        .clone();
    let original = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([-106., -40.], [-6., 40.]),
        },
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([145., 20.15], [245., 100.15]),
        },
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points,
            curved: false,
            bind: true,
        },
    ])?;
    let mut scene = original.scene().clone();
    set(scene.elements[2].make_mut(), "elbowed", &true)?;
    set(
        scene.elements[2].make_mut(),
        "fixedSegments",
        &[fixed_segment()],
    )?;
    let doc = CanvasDocument::open(scene)?;
    let arrow = &doc.drawing().elements[2];
    assert!(arrow.bindings.iter().all(Option::is_some));
    let delta = [30., -18.25];
    let both = CanvasAction::Select {
        ids: doc.drawing().elements[..2]
            .iter()
            .map(|e| e.id.clone())
            .collect(),
    };
    let moved = doc.apply(&[both, CanvasAction::Move { delta }])?;
    let route = &moved.drawing().elements[2];
    assert_eq!(route.bounds, arrow.bounds.translated(delta));
    for key in ["points", "fixedSegments", "startBinding", "endBinding"] {
        assert_eq!(moved.scene().elements[2][key], doc.scene().elements[2][key]);
    }
    for edit in [
        CanvasAction::Move { delta },
        CanvasAction::Resize {
            bounds: CanvasRect::between([-106., -40.], [-11., 55.]),
        },
    ] {
        let error = doc.apply(&[select(&doc, 0), edit]).unwrap_err();
        assert!(error.to_string().contains("route"), "{error}");
    }
    // Moving the route explicitly still detaches unselected targets.
    let detached = doc.apply(&[select(&doc, 2), CanvasAction::Move { delta }])?;
    assert_eq!(detached.drawing().elements[2].bindings, [None, None]);
    assert!(backrefs(&detached, 0)?.is_empty());
    Ok(())
}

#[test]
fn elbows_cut_only_the_local_corner_even_with_empty_constraints() -> Result<()> {
    use crate::interactive_scene_fields::set;

    for segments in [vec![], vec![fixed_segment()]] {
        let mut scene = elbow_fixture()?;
        let record = scene.elements[0].make_mut();
        set(record, "elbowed", &true)?;
        set(record, "fixedSegments", &segments)?;
        let doc = CanvasDocument::open(scene)?;
        let item = &doc.drawing().elements[0];
        assert!(item.fixed_route);
        let path = item.path();
        assert_eq!(path.first(), item.points.first());
        assert_eq!(path.last(), item.points.last());
        // The shorter adjacent leg is 20, so both tangents are 10
        // from the first corner. A second corner has room for 16.
        for at in [
            [34., 0.],
            [41.5, -2.5],
            [44., -10.],
            [179., -20.],
            [195., -4.],
        ] {
            assert!(path.contains(&at), "Missing elbow point {at:?}");
            assert!(item.hit(at, 0.));
        }
        assert!(!item.hit([44., 0.], 0.));
        assert!(path.iter().all(|&p| item.bounds.expand(1e-10).contains(p)));
        assert!(
            doc.apply(&[
                select(&doc, 0),
                CanvasAction::SetPoint {
                    index: 1,
                    at: [28., 2.],
                    bind: false
                }
            ])
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn invalid_or_constrained_bends_leave_the_original_path_intact() -> Result<()> {
    use crate::interactive_scene_fields::set;
    let doc = diagram()?;
    let insert = |index, at| CanvasAction::InsertPoint { index, at };
    let at = [230., 10.];
    let points = &doc.selected().unwrap().points;
    for index in [0, points.len(), usize::MAX] {
        assert!(doc.apply(&[insert(index, at)]).is_err());
    }
    for index in [0, points.len() - 1, usize::MAX] {
        assert!(doc.apply(&[CanvasAction::RemovePoint { index }]).is_err());
    }
    for bad in [points[0], points[1], [f64::NAN, 0.], [0., f64::INFINITY]] {
        assert!(doc.apply(&[insert(1, bad)]).is_err());
    }
    assert!(
        doc.apply(&[CanvasAction::SelectAll, insert(1, at)])
            .is_err()
    );
    assert!(doc.apply(&[select(&doc, 0), insert(1, at)]).is_err());
    let base = elbow_fixture()?;
    for key in ["elbowed", "fixedSegments", "angle", "locked", "type"] {
        let mut scene = base.clone();
        match key {
            "fixedSegments" => set(scene.elements[0].make_mut(), key, &[fixed_segment()])?,
            "type" => set(scene.elements[0].make_mut(), key, &"freedraw")?,
            "angle" => set(scene.elements[0].make_mut(), key, &0.2)?,
            _ => set(scene.elements[0].make_mut(), key, &true)?,
        }
        let doc = CanvasDocument::open(scene)?;
        assert!(doc.drawing().elements[0].bend_handles(0.).next().is_none());
        assert!(doc.apply(&[select(&doc, 0), insert(1, at)]).is_err());
        assert!(
            doc.apply(&[select(&doc, 0), CanvasAction::RemovePoint { index: 1 }])
                .is_err()
        );
        if matches!(key, "elbowed" | "fixedSegments") {
            assert!(
                doc.apply(&[
                    select(&doc, 0),
                    CanvasAction::SetPoint {
                        index: 1,
                        at,
                        bind: false
                    }
                ])
                .is_err()
            );
        }
    }
    Ok(())
}

#[test]
fn loops_follow_their_box_and_keep_their_label_on_the_curve() -> Result<()> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([0., 0.], [100., 80.]),
        },
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![
                [100., 40.],
                [164., 40.],
                [164., -64.],
                [50., -64.],
                [50., 0.],
            ],
            curved: true,
            bind: true,
        },
        CanvasAction::Label {
            text: "retry".into(),
        },
    ])?;
    let arrow = doc.selected().unwrap();
    let owner = &doc.drawing().elements[0];
    assert!(
        arrow
            .bindings
            .iter()
            .all(|b| b.as_ref().unwrap().element_id == owner.id)
    );
    let label = doc.drawing().label_for(&arrow.id).unwrap();
    let delta = [35., 48.];
    let moved = doc.apply(&[select(&doc, 0), CanvasAction::Move { delta }])?;
    let after = moved.drawing().element(&arrow.id).unwrap();
    assert_eq!(after.bounds, arrow.bounds.translated(delta));
    for (p, q) in arrow.points.iter().zip(&after.points) {
        assert_eq!(*q, [p[0] + delta[0], p[1] + delta[1]]);
    }
    assert_eq!(after.bindings, arrow.bindings);
    assert_eq!(backrefs(&moved, 0)?, from_ref(&arrow.id));
    let caption = moved.drawing().label_for(&arrow.id).unwrap();
    let expected = label.bounds.translated(delta);
    assert!((caption.bounds.x - expected.x).abs() < 1e-8);
    assert!((caption.bounds.y - expected.y).abs() < 1e-8);
    // Resizing shifts the interior with the first anchor. The second
    // anchor still follows the top edge of the new box independently.
    let resized = doc.apply(&[
        select(&doc, 0),
        CanvasAction::Resize {
            bounds: CanvasRect::between([10., 20.], [170., 140.]),
        },
    ])?;
    let points = &resized.drawing().element(&arrow.id).unwrap().points;
    assert_eq!(
        points,
        &[
            [176., 80.],
            [234., 80.],
            [234., -24.],
            [120., -24.],
            [90., 14.]
        ]
    );
    Ok(())
}

#[test]
fn unrelated_edits_keep_connected_records_shared_and_older_revisions_intact() -> Result<()> {
    let doc = diagram()?.apply(&[CanvasAction::Shape {
        kind: CanvasElementKind::Rectangle,
        bounds: CanvasRect::between([700., 0.], [900., 100.]),
    }])?;
    let original = facet_json::to_string(doc.scene())?;
    let fields = &doc.scene().elements;
    let move_by = CanvasAction::Move { delta: [0., 23.] };
    for action in [move_by.clone(), CanvasAction::Delete] {
        let next = doc.apply(&[action])?;
        for (i, row) in fields[..3].iter().enumerate() {
            assert!(
                ptr::eq(&**row, &*next.scene().elements[i]),
                "Unrelated edit copied connected record {i}"
            );
        }
        assert_ne!(fields[3], next.scene().elements[3]);
    }
    let moved = doc.apply(&[select(&doc, 0), move_by])?;
    let after = &moved.scene().elements;
    assert_ne!(fields[0], after[0]);
    assert_ne!(fields[2], after[2]);
    for i in [1, 3] {
        assert!(ptr::eq(&*fields[i], &*after[i]));
    }
    assert_eq!(original, facet_json::to_string(doc.scene())?);
    Ok(())
}

#[test]
fn endpoints_follow_their_targets_and_round_trip_in_both_directions() -> Result<()> {
    let doc = diagram()?;
    let arrow = doc.selected().unwrap();
    let first = &doc.drawing().elements[0].id;
    let second = &doc.drawing().elements[1].id;
    assert_eq!(arrow.points, [[106., 40.], [180., -30.], [294., 40.]]);
    for (side, target) in [first, second].into_iter().enumerate() {
        let binding = arrow.bindings[side].as_ref().unwrap();
        assert_eq!(&binding.element_id, target);
        assert_eq!(binding.mode, Some(CanvasBindingMode::Orbit));
        assert_eq!(binding.fixed_point, Some([1. - side as f64, 0.5]));
        assert_eq!(backrefs(&doc, side)?, from_ref(&arrow.id));
    }
    let moved = doc.apply(&[
        select(&doc, 0),
        CanvasAction::Move { delta: [16., 33.] },
        select(&doc, 1),
        CanvasAction::Resize {
            bounds: CanvasRect::between([350., 40.], [500., 160.]),
        },
    ])?;
    assert_eq!(
        moved.drawing().elements[2].points,
        [[122., 73.], [180., -30.], [344., 100.]]
    );
    let temp = tempfile::tempdir()?;
    let assets = CanvasStore::new(temp.path().to_owned()).assets();
    let exported = moved.scene().excalidraw_json(&assets)?;
    assert!(exported.contains("\"fixedPoint\""));
    assert!(exported.contains("\"mode\":\"orbit\""));
    let reopened = CanvasDocument::open(CanvasScene::import_excalidraw(&exported, &assets)?)?;
    assert_eq!(moved.drawing(), reopened.drawing());
    let edited = reopened.apply(&[
        select(&doc, 2),
        CanvasAction::SetPoint {
            index: 0,
            at: [122., 72.],
            bind: false,
        },
    ])?;
    assert!(backrefs(&edited, 0)?.is_empty());
    assert!(edited.selected().unwrap().bindings[0].is_none());
    assert_eq!(backrefs(&edited, 1)?, from_ref(&arrow.id));
    let reattached = edited.apply(&[CanvasAction::SetPoint {
        index: 0,
        at: [122., 72.],
        bind: true,
    }])?;
    assert_eq!(backrefs(&reattached, 0)?, from_ref(&arrow.id));
    assert_eq!(reattached.drawing(), moved.drawing());
    let edited = reattached.apply(&[CanvasAction::SetPoint {
        index: 1,
        at: [200., 10.],
        bind: true,
    }])?;
    assert_eq!(edited.selected().unwrap().bindings, arrow.bindings);
    let detached = edited.apply(&[CanvasAction::Move { delta: [12., 4.] }])?;
    assert_eq!(detached.selected().unwrap().bindings, [None, None]);
    assert!(backrefs(&detached, 0)?.is_empty());
    assert!(backrefs(&detached, 1)?.is_empty());
    Ok(())
}

#[test]
fn duplicate_retargets_internal_connections_and_deletion_cleans_live_references() -> Result<()> {
    let doc = diagram()?;
    let duplicate = doc.apply(&[
        CanvasAction::SelectAll,
        CanvasAction::Duplicate { delta: [40., 80.] },
        CanvasAction::Move { delta: [0., 4.] },
    ])?;
    let elements = &duplicate.drawing().elements;
    assert_eq!(elements[2].points, doc.selected().unwrap().points);
    assert_eq!(
        elements[5].points,
        [[146., 124.], [220., 54.], [334., 124.]]
    );
    for side in 0..2 {
        assert_eq!(backrefs(&duplicate, side)?, [elements[2].id.clone()]);
        assert_eq!(backrefs(&duplicate, 3 + side)?, [elements[5].id.clone()]);
        assert_eq!(
            elements[5].bindings[side].as_ref().unwrap().element_id,
            elements[3 + side].id
        );
    }
    let removed = duplicate.apply(&[select(&duplicate, 3), CanvasAction::Delete])?;
    let remaining = removed.drawing().element(&elements[5].id).unwrap();
    assert_eq!(remaining.points, elements[5].points);
    assert!(remaining.bindings[0].is_none());
    assert!(remaining.bindings[1].is_some());
    let no_arrow = removed.apply(&[select(&duplicate, 5), CanvasAction::Delete])?;
    assert!(backrefs(&no_arrow, 4)?.is_empty());
    assert_eq!(backrefs(&no_arrow, 0)?, [elements[2].id.clone()]);
    Ok(())
}

#[test]
fn edited_legacy_and_current_bindings_preserve_opaque_metadata() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let assets = CanvasStore::new(temp.path().to_owned()).assets();
    let raw = r#"{"type":"excalidraw","version":2,"elements":[
      {"id":"box","type":"rectangle","x":0,"y":0,"width":100,"height":40,
       "boundElements":[{"id":"label","type":"text","future":true},{"id":"old","type":"arrow"},{"id":"modern","type":"arrow"}]},
      {"id":"old","type":"arrow","x":105,"y":20,"width":120,"height":0,"points":[[0,0],[120,0]],
       "startBinding":{"elementId":"box","focus":0,"gap":5,"other":9999}},
      {"id":"modern","type":"arrow","x":50,"y":46,"width":0,"height":70,"points":[[0,0],[0,70]],
       "startBinding":{"elementId":"box","fixedPoint":[0.5,1],"mode":"orbit","unknown":[8,9]}}
    ],"files":{}}"#;
    let doc = CanvasDocument::open(CanvasScene::import_excalidraw(raw, &assets)?)?;
    let moved = doc.apply(&[select(&doc, 0), CanvasAction::Move { delta: [-20., 40.] }])?;
    for i in 1..=2 {
        assert_eq!(
            moved.scene().elements[i]["startBinding"],
            doc.scene().elements[i]["startBinding"]
        );
    }
    assert_eq!(moved.drawing().elements[1].points[0], [85., 60.]);
    assert_eq!(moved.drawing().elements[2].points[0], [30., 86.]);
    let changed = moved.apply(&[select(&doc, 1), CanvasAction::Delete])?;
    assert_eq!(
        backrefs(&changed, 0)?,
        [doc.drawing().elements[2].id.clone()]
    );
    assert!(
        changed.scene().elements[0]["boundElements"]
            .as_str()
            .contains("\"future\":true")
    );
    Ok(())
}

#[test]
fn snap_respects_zoom_and_free_paths_remain_precise() -> Result<()> {
    let doc = diagram()?;
    let points = [[120., 40.], [200., 40.]];
    let mut snapped = points;
    let drawing = doc.drawing();
    assert_eq!(drawing.snap_arrow(&mut snapped, 1., None), [None, None]);
    assert!(drawing.snap_arrow(&mut snapped, 0.2, None)[0].is_some());
    assert_eq!(snapped, [[106., 40.], [200., 40.]]);
    let mut inside = [[30., 20.], [75., 60.]];
    assert_eq!(drawing.snap_arrow(&mut inside, 1., None), [None, None]);
    let free = doc.apply(&[CanvasAction::Path {
        kind: CanvasElementKind::Arrow,
        points: snapped.to_vec(),
        bind: false,
        curved: false,
    }])?;
    assert_eq!(free.selected().unwrap().bindings, [None, None]);
    assert_eq!(free.selected().unwrap().points, snapped);
    Ok(())
}

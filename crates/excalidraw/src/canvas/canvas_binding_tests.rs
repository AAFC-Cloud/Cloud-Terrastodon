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

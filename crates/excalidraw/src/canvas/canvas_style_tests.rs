use super::CanvasAction;
use super::CanvasAssetDigest;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasImageMime;
use super::CanvasPathEnd;
use super::CanvasRect;
use super::CanvasScene;
use crate::ExcalidrawArrowhead;
use crate::ExcalidrawFillStyle;
use crate::ExcalidrawStrokeStyle;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;

fn shape() -> CanvasAction {
    CanvasAction::Shape {
        kind: CanvasElementKind::Rectangle,
        bounds: CanvasRect::between([20., 50.], [320., 140.]),
    }
}

fn arrow() -> CanvasAction {
    CanvasAction::Path {
        kind: CanvasElementKind::Arrow,
        points: vec![[15., 25.], [40., 0.], [270., 10.]],
        curved: false,
        bind: false,
    }
}

fn style() -> Result<CanvasAction> {
    Ok(CanvasAction::Style {
        stroke: Some("#12507a".into()),
        fill: Some("#cceedd".into()),
        weight: Some(3.),
        pattern: Some(ExcalidrawStrokeStyle::Dashed),
        rounded: Some(false),
        opacity: Some(73u8.try_into()?),
    })
}

fn paste(from: &CanvasDocument) -> Result<CanvasAction> {
    Ok(CanvasAction::PasteStyle {
        style: Box::new(from.copied_style()?),
    })
}

#[test]
fn style_transfer_keeps_words_geometry_and_extensions_and_repeating_it_is_a_no_op() -> Result<()> {
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let source = blank.apply(&[
        shape(),
        style()?,
        CanvasAction::Label {
            text: "Private source text".into(),
        },
        arrow(),
    ])?;
    let mut scene = source.scene().clone();
    let owner = scene.elements[0].make_mut();
    set(owner, "fillStyle", &ExcalidrawFillStyle::Hachure)?;
    set(owner, "roughness", &1.2)?;
    set(owner, "opacity", &73.25)?;
    set(scene.elements[1].make_mut(), "strokeColor", &"#000099")?;
    let ids = source
        .drawing()
        .elements
        .iter()
        .rev()
        .filter(|e| e.label.is_none())
        .map(|e| e.id.clone())
        .collect();
    let selected = CanvasDocument::open(scene)?.apply(&[CanvasAction::Select { ids }])?;
    // This crosses the same typed action boundary as CLI copy-style -> edit.
    let batch = facet_json::to_string(&vec![paste(&selected)?])?;
    assert!(!batch.contains("Private source text"));
    assert!(!batch.contains(&source.drawing().elements[0].id.0));
    let edits: Vec<CanvasAction> = facet_json::from_str(&batch)?;
    let target = blank.apply(&[
        shape(),
        CanvasAction::Label {
            text: "Target label".into(),
        },
    ])?;
    let mut scene = target.scene().clone();
    let target_id = target.selected().unwrap().id.clone();
    let row = scene.elements[0].make_mut();
    set(row, "strokeSharpness", &"round")?;
    set(row, "appExtension", &"keep")?;
    let select = CanvasAction::Select {
        ids: vec![target_id.clone()],
    };
    let dest = CanvasDocument::open(scene.clone())?.apply(std::slice::from_ref(&select))?;
    let result = dest.apply(&edits)?;
    let item = result.selected().unwrap();
    let label = result.drawing().label_for(&target_id).unwrap();
    assert_eq!(item.bounds, dest.selected().unwrap().bounds);
    assert_eq!(item.stroke, "#12507a");
    assert_eq!(item.stroke_style, Some(ExcalidrawStrokeStyle::Dashed));
    assert_eq!(item.fill, "#cceedd");
    assert_eq!(item.opacity, 0.7325);
    assert!(!item.rounded);
    assert_eq!(label.stroke, "#000099");
    assert_eq!(label.opacity, 0.73);
    assert_eq!(label.text.as_deref(), Some("Target label"));
    let row = &result.scene().elements[0];
    assert_eq!(number(row, "roughness"), Some(1.2));
    assert_eq!(string(row, "fillStyle").as_deref(), Some("hachure"));
    assert_eq!(string(row, "appExtension").as_deref(), Some("keep"));
    assert!(result.apply(&edits)?.same_content(&result));

    set(scene.elements[1].make_mut(), "locked", &true)?;
    let locked = CanvasDocument::open(scene)?.apply(&[select])?;
    assert!(
        locked
            .apply(&edits)
            .unwrap_err()
            .to_string()
            .contains("locked")
    );
    assert_eq!(
        locked.selected().unwrap().stroke,
        dest.selected().unwrap().stroke
    );
    Ok(())
}

#[test]
fn only_arrows_transfer_markers_and_unknown_markers_are_protected() -> Result<()> {
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let source = blank.apply(&[
        arrow(),
        style()?,
        CanvasAction::Arrowhead {
            at: CanvasPathEnd::Start,
            shape: Some(ExcalidrawArrowhead::Circle),
        },
        CanvasAction::Arrowhead {
            at: CanvasPathEnd::End,
            shape: None,
        },
    ])?;
    let target = blank.apply(&[
        arrow(),
        CanvasAction::Label {
            text: "Keep".into(),
        },
    ])?;
    let line = target.selected().unwrap();
    let original_label = target.drawing().label_for(&line.id);
    let changed = target.apply(&[paste(&source)?])?;
    let styled = changed.selected().unwrap();
    assert_eq!(styled.points, line.points);
    assert_eq!(styled.start_arrowhead, Some(ExcalidrawArrowhead::Circle));
    assert_eq!(styled.end_arrowhead, None);
    assert_eq!(changed.drawing().label_for(&line.id), original_label);
    let restyled = changed.apply(&[paste(&blank.apply(&[shape()])?)?])?;
    assert_eq!(
        restyled.selected().unwrap().start_arrowhead,
        styled.start_arrowhead
    );
    assert_eq!(restyled.selected().unwrap().end_arrowhead, None);
    let mut scene = target.scene().clone();
    set(
        scene.elements[0].make_mut(),
        "startArrowhead",
        &"futureMarker",
    )?;
    let unknown = CanvasDocument::open(scene)?.apply(&[CanvasAction::Select {
        ids: vec![line.id.clone()],
    }])?;
    assert!(unknown.copied_style().is_err());
    assert!(unknown.apply(&[paste(&source)?]).is_err());
    Ok(())
}

#[test]
fn unknown_and_malformed_strokes_survive_until_explicitly_restyled() -> Result<()> {
    let shape = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[shape()])?;
    for invalid in [false, true] {
        let mut scene = shape.scene().clone();
        let row = scene.elements[0].make_mut();
        let issue = if invalid {
            set(row, "strokeStyle", &42)?;
            "malformed"
        } else {
            set(row, "strokeStyle", &"futureStyle")?;
            "unrecognized"
        };
        let original = row["strokeStyle"].clone();
        let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
        assert!(
            doc.drawing()
                .warnings
                .iter()
                .any(|w| w.contains(issue) && w.contains("strokeStyle"))
        );
        assert!(doc.copied_style().is_err());
        assert!(doc.apply(&[paste(&shape)?]).is_err());
        let moved = doc.apply(&[CanvasAction::Move { delta: [15., 5.] }])?;
        assert_eq!(moved.scene().elements[0]["strokeStyle"], original);
        assert!(moved.apply(&[style()?])?.drawing().warnings.is_empty());
    }
    Ok(())
}

#[test]
fn copied_rounding_curves_arrows_but_leaves_ellipses_and_freehand_paths_alone() -> Result<()> {
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let curved = blank.apply(&[shape()])?;
    let target = blank.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Ellipse,
            bounds: CanvasRect::between([0., 0.], [72., 48.]),
        },
        CanvasAction::Path {
            kind: CanvasElementKind::Freedraw,
            points: vec![[0., 0.], [15., 5.], [10., 10.]],
            curved: false,
            bind: false,
        },
        arrow(),
        CanvasAction::SelectAll,
    ])?;
    let after = target.apply(&[paste(&curved)?])?;
    for index in [0, 1] {
        let before = &target.scene().elements[index];
        let row = &after.scene().elements[index];
        assert_eq!(row.get("roundness"), before.get("roundness"));
        assert_eq!(row.get("strokeSharpness"), before.get("strokeSharpness"));
    }
    let line = &after.drawing().elements[2];
    assert!(line.rounded);
    assert!(line.path().len() > line.points.len());
    Ok(())
}

#[test]
fn bad_paint_reports_the_element_and_preserves_future_fill_modes() -> Result<()> {
    let original = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[shape()])?;
    let id = &original.selected().unwrap().id.0;
    let mut invalid = original.scene().clone();
    set(invalid.elements[0].make_mut(), "opacity", &"half")?;
    let error = CanvasDocument::open(invalid).unwrap_err();
    let diagnostic = format!("{error:#}");
    assert!(
        diagnostic.contains("opacity") && diagnostic.contains(id),
        "{diagnostic}"
    );

    for key in ["fillStyle", "roughness"] {
        let mut scene = original.scene().clone();
        set(scene.elements[0].make_mut(), key, &"future")?;
        let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
        for error in [
            doc.copied_style().unwrap_err(),
            doc.apply(&[paste(&original)?]).unwrap_err(),
        ] {
            let diagnostic = format!("{error:#}");
            assert!(
                diagnostic.contains(id) && diagnostic.contains(key),
                "{diagnostic}"
            );
        }
        let moved = doc.apply(&[CanvasAction::Move { delta: [9., 1.] }])?;
        assert_eq!(
            string(&moved.scene().elements[0], key).as_deref(),
            Some("future")
        );
    }
    Ok(())
}

#[test]
fn an_image_lends_only_its_opacity_and_never_its_asset() -> Result<()> {
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let source = blank
        .place_image(
            CanvasAssetDigest::of(b"original"),
            CanvasImageMime::Png,
            None,
            CanvasRect::between([0., 0.], [170., 80.]),
        )?
        .apply(&[CanvasAction::Style {
            opacity: Some(40u8.try_into()?),
            weight: None,
            pattern: None,
            stroke: None,
            fill: None,
            rounded: None,
        }])?;
    assert!(source.apply(&[style()?]).is_err());
    let dest = blank.apply(&[arrow(), style()?])?;
    let result = dest.apply(&[paste(&source)?])?;
    let mut expected = dest.selected().unwrap().clone();
    expected.opacity = 0.4;
    assert_eq!(result.selected(), Some(&expected));
    assert!(result.scene().files.is_empty());
    let faded = source.apply(&[paste(&dest)?])?;
    assert_eq!(faded.selected().unwrap().opacity, 0.73);
    assert_eq!(faded.scene().files, source.scene().files);
    assert_eq!(
        faded.selected().unwrap().file_id,
        source.selected().unwrap().file_id
    );
    Ok(())
}

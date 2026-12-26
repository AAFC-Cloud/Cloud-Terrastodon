use super::CanvasAction;
use super::CanvasAssets;
use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasHistoryAction;
use super::CanvasImage;
use super::CanvasImageCrop;
use super::CanvasImageFlip;
use super::CanvasRaster;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasStore;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use std::f64::consts::FRAC_PI_2;

fn image(assets: &CanvasAssets) -> Result<CanvasDocument> {
    let doc = CanvasDocument::open(CanvasScene::blank()?)?;
    let pixels = CanvasRaster::from_rgba(160, 80, vec![175; 160 * 80 * 4])?;
    CanvasImage::paste(assets, &pixels)?.place(&doc, [0., 0.], Some(80.0.try_into()?))
}

fn crop() -> CanvasAction {
    CanvasAction::Crop {
        bounds: CanvasRect::between([0., 0.], [80., 80.]),
    }
}

#[test]
fn crop_pan_flip_reopen_undo_and_uncrop_keep_the_same_original() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let assets = store.assets();
    let start = image(&assets)?;
    let old = store.save_copy("Screenshot".parse()?, &start)?;
    let edits = facet_json::from_str::<Vec<CanvasAction>>(
        r#"[
        {"op":"select_all"},
        {"op":"crop","bounds":{"x":0,"y":0,"width":80,"height":80}},
        {"op":"pan_crop","origin":[20,0]},
        {"op":"flip_image","axis":"horizontal"}
    ]"#,
    )?;
    let changed = store.apply(&old, &edits)?;
    let doc = &changed.document;
    let item = doc.selected().unwrap();
    assert_eq!(item.uv, [[0.625, 0.], [0.125, 1.]]);
    assert_eq!(item.bounds, CanvasRect::between([-40., -20.], [0., 20.]));
    let wire = doc.scene().excalidraw_json(&assets)?;
    let reopened = CanvasDocument::open(CanvasScene::import_excalidraw(&wire, &assets)?)?;
    assert_eq!(doc.drawing(), reopened.drawing());
    assert_eq!(doc.scene().files, start.scene().files);
    let raw = non_null(&doc.scene().elements[0], "crop").unwrap();
    let crop: SceneFields = facet_json::from_str(raw)?;
    for (key, value) in [
        ("naturalWidth", 160.),
        ("naturalHeight", 80.),
        ("x", 20.),
        ("width", 80.),
    ] {
        assert_eq!(number(&crop, key), Some(value));
    }
    let undone = store.change_history(&changed, CanvasHistoryAction::Undo)?;
    assert_eq!(undone.document.scene(), start.scene());
    let redone = store.change_history(&undone, CanvasHistoryAction::Redo)?;
    assert_eq!(redone.document.scene(), doc.scene());
    let restored = store.apply(&redone, &[CanvasAction::SelectAll, CanvasAction::ResetCrop])?;
    let item = restored.document.selected().unwrap();
    assert_eq!(item.bounds, CanvasRect::between([-70., -20.], [10., 20.]));
    assert_eq!(item.uv, [[1., 0.], [0., 1.]]);
    assert!(non_null(&restored.document.scene().elements[0], "crop").is_none());
    assert_eq!(restored.document.scene().files, start.scene().files);
    Ok(())
}

#[test]
fn repeating_a_crop_or_pan_on_fractional_texture_coordinates_is_an_exact_noop() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let source = image(&store.assets())?;
    for width in [13., 22., 57.5] {
        let original = store.save_copy("Repeated crop".parse()?, &source)?;
        let bounds = CanvasRect::between([1., 2.], [1. + width, 64.]);
        let crop = CanvasAction::Crop { bounds };
        let cropped = store.apply(&original, &[CanvasAction::SelectAll, crop.clone()])?;
        for action in [crop, CanvasAction::PanCrop { origin: [1., 2.] }] {
            let repeated = store.apply(&cropped, std::slice::from_ref(&action))?;
            assert_eq!(
                repeated.summary.revision.number, cropped.summary.revision.number,
                "Unexpected revision for {action:?} at width {width}"
            );
            assert_eq!(repeated.document.scene(), cropped.document.scene());
            assert_eq!(repeated.document.drawing(), cropped.document.drawing());
        }
    }
    Ok(())
}

#[test]
fn rotated_and_mirrored_handle_preview_keeps_the_same_world_pixels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut scene = image(&assets)?.scene().clone();
    set(scene.elements[0].make_mut(), "angle", &FRAC_PI_2)?;
    let flipped = CanvasDocument::open(scene)?.apply(&[
        CanvasAction::SelectAll,
        CanvasAction::FlipImage {
            axis: CanvasImageFlip::Horizontal,
        },
    ])?;
    let initial = flipped.selected().unwrap();
    assert_eq!(initial.angle, -FRAC_PI_2);
    let preview = CanvasImageCrop::resolve(initial, [160, 80], &crop())?.preview(initial);
    let changed = assets.prepare_edit(&flipped, &[crop()], None)?;
    assert_eq!(changed.selected(), Some(&preview));
    let [x, y] = preview.bounds.center();
    assert!(x.abs() < 1e-10 && (y + 20.).abs() < 1e-10);
    let reset = assets.prepare_edit(&changed, &[CanvasAction::ResetCrop], None)?;
    let item = reset.selected().unwrap();
    assert_eq!(item.uv, initial.uv);
    assert!(item.bounds.center().iter().all(|n| n.abs() < 1e-10));
    Ok(())
}

#[test]
fn new_arrow_snaps_in_the_turned_image_frame_and_preserves_the_local_gap() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut scene = image(&assets)?.scene().clone();
    set(scene.elements[0].make_mut(), "angle", &FRAC_PI_2)?;
    let start = CanvasDocument::open(scene)?.apply(&[CanvasAction::SelectAll])?;
    let doc = start.apply(&[CanvasAction::Path {
        kind: CanvasElementKind::Arrow,
        points: vec![[0., 39.], [0., 120.]],
        curved: false,
        bind: true,
    }])?;
    let arrow = doc.selected().unwrap();
    let binding = arrow.bindings[0].as_ref().unwrap();
    assert_eq!(binding.fixed_point, Some([1., 0.5]));
    assert_eq!(binding.element_id, start.selection[0]);
    let [x, y] = arrow.points[0];
    assert!(x.abs() < 1e-10 && y > 40.);
    let result = assets.prepare_edit(
        &doc,
        &[
            CanvasAction::Select {
                ids: start.selection,
            },
            crop(),
        ],
        None,
    )?;
    let moved = &result.drawing().elements[1];
    assert!(moved.points[0][0].abs() < 1e-10);
    assert!((moved.points[0][1] - (y - 40.)).abs() < 1e-10);
    assert_eq!(moved.bindings, arrow.bindings);
    Ok(())
}

#[test]
fn rotated_crop_and_flip_follow_imported_bindings_and_protect_fixed_arrows() -> Result<()> {
    use super::canvas_document::path_geometry;
    use std::f64::consts::FRAC_1_SQRT_2;
    use std::f64::consts::FRAC_PI_4;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let start = image(&assets)?;
    let select = CanvasAction::Select {
        ids: start.selection.clone(),
    };
    let bound = start.apply(&[CanvasAction::Path {
        kind: CanvasElementKind::Arrow,
        points: vec![[40., 0.], [100., 100.], [200., 0.]],
        curved: false,
        bind: true,
    }])?;
    let connector = bound.selected().unwrap();
    let mut points = connector.points.clone();
    let x = points[0][0] * FRAC_1_SQRT_2;
    points[0] = [x, x];
    let mut scene = bound.scene().clone();
    set(scene.elements[0].make_mut(), "angle", &FRAC_PI_4)?;
    path_geometry(scene.elements[1].make_mut(), &points)?;
    let original = CanvasDocument::open(scene.clone())?.apply(std::slice::from_ref(&select))?;
    let check = |change: CanvasAction, expected: [f64; 2]| -> Result<()> {
        let edited = assets.prepare_edit(&original, std::slice::from_ref(&change), None)?;
        let arrow = &edited.drawing().elements[1];
        let [a, b] = arrow.points[0];
        assert!(
            (a - expected[0]).abs() < 1e-10 && (b - expected[1]).abs() < 1e-10,
            "{change:?} moved the tip to {:?}, expected {expected:?}",
            arrow.points[0]
        );
        assert_eq!(&arrow.points[1..], &points[1..]);
        assert_eq!(arrow.bindings, connector.bindings);
        for key in ["locked", "elbowed"] {
            let mut protected = scene.clone();
            set(protected.elements[1].make_mut(), key, &true)?;
            let doc = CanvasDocument::open(protected.clone())?;
            let error = assets
                .prepare_edit(&doc, &[select.clone(), change.clone()], None)
                .unwrap_err();
            let expected = if key == "locked" {
                connector.id.0.as_str()
            } else {
                "fixed"
            };
            assert!(
                error.to_string().contains(expected),
                "{key} failed with {error}"
            );
            assert_eq!(doc.scene(), &protected);
        }
        Ok(())
    };
    check(
        CanvasAction::FlipImage {
            axis: CanvasImageFlip::Horizontal,
        },
        [x, -x],
    )?;
    check(crop(), [x - 40. * FRAC_1_SQRT_2; 2])?;
    Ok(())
}

#[test]
fn crop_repositions_bound_tips_and_respects_locked_routes_atomically() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let start = image(&assets)?;
    let image = CanvasAction::Select {
        ids: start.selection.clone(),
    };
    let doc = start.apply(&[
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[40., 0.], [200., 0.]],
            curved: false,
            bind: true,
        },
        image.clone(),
    ])?;
    let arrow = &doc.drawing().elements[1];
    assert!(arrow.bindings[0].is_some());
    let changed = assets.prepare_edit(&doc, &[crop()], None)?;
    let after = &changed.drawing().elements[1];
    assert_eq!(after.points[0][0], arrow.points[0][0] - 40.);
    assert_eq!(after.points[1], arrow.points[1]);
    let mut scene = doc.scene().clone();
    set(scene.elements[1].make_mut(), "locked", &true)?;
    let locked = CanvasDocument::open(scene.clone())?;
    let result = assets.prepare_edit(
        &locked,
        &[
            image,
            CanvasAction::FlipImage {
                axis: CanvasImageFlip::Vertical,
            },
            crop(),
        ],
        None,
    );
    assert!(result.unwrap_err().to_string().contains(&arrow.id.0));
    assert_eq!(locked.scene(), &scene);
    Ok(())
}

#[test]
fn invalid_crops_fail_and_unknown_crop_metadata_survives_reset() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let original = image(&assets)?;
    let doc = assets.prepare_edit(&original, &[crop()], None)?;
    for invalid in [
        CanvasAction::Crop {
            bounds: CanvasRect::default(),
        },
        CanvasAction::Crop {
            bounds: CanvasRect::between([1., 0.], [161., 80.]),
        },
        CanvasAction::PanCrop { origin: [-1., 0.] },
        CanvasAction::PanCrop {
            origin: [f64::NAN, 0.],
        },
        CanvasAction::PanCrop { origin: [81., 0.] },
    ] {
        assert!(assets.prepare_edit(&doc, &[invalid], None).is_err());
    }
    let mut scene = doc.scene().clone();
    let fields = scene.elements[0].make_mut();
    let mut nested = facet_json::from_str::<SceneFields>(non_null(fields, "crop").unwrap())?;
    set(&mut nested, "vendorAnchor", &"top")?;
    set(fields, "crop", &nested)?;
    let reset = assets.prepare_edit(
        &CanvasDocument::open(scene)?,
        &[CanvasAction::SelectAll, CanvasAction::ResetCrop],
        None,
    )?;
    let nested =
        facet_json::from_str::<SceneFields>(non_null(&reset.scene().elements[0], "crop").unwrap())?;
    assert_eq!(string(&nested, "vendorAnchor").as_deref(), Some("top"));
    assert_eq!(original.drawing(), reset.drawing());
    Ok(())
}

use super::*;
use crate::CanvasAction;
use crate::CanvasImage;
use crate::CanvasScene;
use crate::CanvasStore;
use crate::CanvasViewport;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use resvg::usvg;
use std::f64::consts::FRAC_PI_2;
use std::fs;
use std::io::Cursor;
use teamy_cancellation::CancellationToken;

#[test]
fn clipboard_raster_and_static_png_agree_for_selection_and_full_drawing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let pixels = CanvasRaster::from_rgba(4, 4, [205, 12, 147, 190].repeat(16))?;
    let mixed = CanvasImage::paste(&assets, &pixels)?
        .place(&blank, [50., 10.], Some(60.0.try_into()?))?
        .apply(&[CanvasAction::Text {
            at: [-109., 4.],
            text: "Status".into(),
        }])?;
    let full = mixed.apply(&[CanvasAction::Select { ids: Vec::new() }])?;
    let huge = full.apply(&[
        CanvasAction::Text {
            at: [-16000., 17000.],
            text: "Far".into(),
        },
        CanvasAction::Select { ids: Vec::new() },
    ])?;
    CancellationToken::new().with_scope(|scope| {
        assert!(assets.clipboard_image(&blank, &scope).is_err());
        let Err(error) = assets.clipboard_image(&huge, &scope) else {
            panic!("Should offer streaming PNG for a very large clipboard render");
        };
        assert!(error.to_string().contains("export a PNG"));
        for (doc, region) in [
            (&mixed, CanvasExportRegion::Selection),
            (&full, CanvasExportRegion::All),
        ] {
            let expected = CanvasExportOptions {
                region,
                ..Default::default()
            };
            let renderer = CanvasRender::new(doc, &assets, expected)?;
            let mut png = Vec::new();
            renderer.png(&mut png, &scope)?;
            let (png, _) = CanvasRaster::decode(&png)?;
            let copy = assets.clipboard_image(doc, &scope)?;
            assert_eq!(copy.size(), png.size());
            assert_eq!(copy.bytes(), png.bytes());
        }
        Ok(())
    })
}

#[test]
fn selection_filters_overlapping_layers_before_opening_images_and_keeps_labels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let owner = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([20., 20.], [200., 90.]),
        },
        CanvasAction::Label { text: "CT".into() },
    ])?;
    let pixels = CanvasRaster::from_rgba(4, 4, [174, 12, 245, 255].repeat(16))?;
    let image = CanvasImage::paste(&assets, &pixels)?;
    let mixed = image
        .place(&owner, [110., 55.], Some(320.0.try_into()?))?
        .apply(&[
            CanvasAction::Text {
                at: [50., 40.],
                text: "Unselected".into(),
            },
            CanvasAction::Select {
                ids: owner.selection.clone(),
            },
        ])?;
    assert_eq!(owner.selection.len(), 1);
    assert_eq!(owner.drawing().elements.len(), 2);
    let render = |doc: &CanvasDocument, region| -> Result<_> {
        let options = CanvasExportOptions {
            region,
            scale: Some(1.5),
            ..Default::default()
        };
        let renderer = CanvasRender::new(doc, &assets, options)?;
        let mut png = Vec::new();
        let mut svg = Vec::new();
        CancellationToken::new().with_scope(|scope| {
            renderer.write_png(&mut png, 7, 4096, &scope)?;
            renderer.svg(&mut svg, &scope)
        })?;
        Ok((png, svg, renderer.source_reads.get()))
    };
    let reference = render(&owner, CanvasExportRegion::All)?;
    assert_eq!(reference.2, 0);
    assert_ne!(render(&mixed, CanvasExportRegion::All)?.0, reference.0);
    fs::write(assets.path(image.digest()), b"unreadable background")?;
    assert_eq!(render(&mixed, CanvasExportRegion::Selection)?, reference);
    Ok(())
}

#[test]
fn arrowhead_paint_hit_test_and_terminal_length_agree() -> Result<()> {
    use crate::CanvasPathEnd;
    use crate::ExcalidrawArrowhead;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[-60., 0.], [60., 0.]],
            curved: false,
            bind: false,
        },
        CanvasAction::Arrowhead {
            at: CanvasPathEnd::Start,
            shape: Some(ExcalidrawArrowhead::CircleOutline),
        },
        CanvasAction::Arrowhead {
            at: CanvasPathEnd::End,
            shape: Some(ExcalidrawArrowhead::Triangle),
        },
    ])?;
    let arrow = doc.selected().unwrap();
    assert!(arrow.hit([-66., 0.], 0.));
    assert!(arrow.hit([49., 3.], 0.));
    for image in static_views(&assets, doc.scene().clone(), [180., 60.])? {
        assert_eq!(pixel(&image, 33, 30), [255; 4]); // paper masks shaft
        assert!(pixel(&image, 42, 30)[0] < 90);
        assert!(pixel(&image, 139, 33)[0] < 90); // solid triangle
    }
    let bar = doc.apply(&[CanvasAction::Arrowhead {
        at: CanvasPathEnd::End,
        shape: Some(ExcalidrawArrowhead::Bar),
    }])?;
    let item = bar.selected().unwrap();
    assert!(item.visible_bounds().contains([60., 15.]));
    assert!(item.hit([60., 14.], 0.));
    let short = bar.apply(&[CanvasAction::InsertPoint {
        index: 1,
        at: [60., 5.],
    }])?;
    let item = short.selected().unwrap();
    let heads = item.arrowheads(&item.path());
    assert!(
        heads[1]
            .points()
            .iter()
            .all(|p| p[1].abs() < 1e-9 && (p[0] - 60.).abs() < 6.)
    );
    Ok(())
}

#[test]
fn transparent_paper_leaves_hollow_markers_clear_in_png_and_svg() -> Result<()> {
    use crate::CanvasPathEnd;
    use crate::ExcalidrawArrowhead;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[-60., 0.], [60., 0.]],
            curved: false,
            bind: false,
        },
        CanvasAction::Arrowhead {
            at: CanvasPathEnd::Start,
            shape: Some(ExcalidrawArrowhead::CircleOutline),
        },
        CanvasAction::Arrowhead {
            at: CanvasPathEnd::End,
            shape: Some(ExcalidrawArrowhead::CardinalityZeroOrMany),
        },
        CanvasAction::Style {
            stroke: None,
            fill: None,
            weight: None,
            pattern: None,
            rounded: None,
            opacity: Some(50u8.try_into()?),
        },
    ])?;
    let mut scene = doc.scene().clone();
    let mut app = SceneFields::new();
    set(&mut app, "viewBackgroundColor", &"transparent")?;
    set(&mut scene.header, "appState", &app)?;
    for image in static_views(&assets, scene, [180., 60.])? {
        // The first circle is centered on the endpoint, the second is
        // inset. Keep the line visible on both sides of the second one.
        assert_eq!(pixel(&image, 33, 30)[3], 0);
        assert_eq!(pixel(&image, 127, 30)[3], 0);
        for x in [44, 90, 116, 139] {
            assert!((120..136).contains(&pixel(&image, x, 30)[3]), "at {x}");
        }
    }
    Ok(())
}

#[test]
fn older_and_unknown_markers_survive_unrelated_edits() -> Result<()> {
    use crate::CanvasPathEnd;
    use crate::ExcalidrawArrowhead;

    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[CanvasAction::Path {
        kind: CanvasElementKind::Arrow,
        points: vec![[0., 0.], [100., 0.]],
        curved: false,
        bind: false,
    }])?;
    let mut scene = doc.scene().clone();
    set(scene.elements[0].make_mut(), "startArrowhead", &"dot")?;
    set(
        scene.elements[0].make_mut(),
        "endArrowhead",
        &"crowfoot_one_or_many",
    )?;
    let legacy = CanvasDocument::open(scene.clone())?;
    let arrow = &legacy.drawing().elements[0];
    assert!(legacy.drawing().warnings.is_empty());
    assert_eq!(arrow.arrowheads(&arrow.path()).len(), 3);
    assert_eq!(arrow.start_arrowhead, Some(ExcalidrawArrowhead::Circle));

    set(
        scene.elements[0].make_mut(),
        "endArrowhead",
        &"future_marker",
    )?;
    let changed = CanvasDocument::open(scene.clone())?.apply(&[
        CanvasAction::SelectAll,
        CanvasAction::Move { delta: [10., 5.] },
        CanvasAction::Arrowhead {
            at: CanvasPathEnd::Start,
            shape: None,
        },
    ])?;
    assert!(
        changed
            .drawing()
            .warnings
            .iter()
            .any(|w| w.contains("endArrowhead"))
    );
    use crate::CanvasArrowheadSelection;
    assert_eq!(
        changed.selected_arrowheads(),
        Some([
            CanvasArrowheadSelection::Uniform(None),
            CanvasArrowheadSelection::Other
        ])
    );
    let arrow = changed.selected().unwrap();
    assert!(arrow.arrowheads(&arrow.path()).is_empty());
    assert_eq!(
        changed.scene().elements[0]["endArrowhead"],
        scene.elements[0]["endArrowhead"]
    );
    Ok(())
}

#[test]
fn png_reports_actual_glyph_substitutions_without_losing_the_editable_label() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("library"));
    let base = store.create("Text".parse()?, None, CanvasScene::blank()?)?;
    let source = "Archive \u{10fffd}";
    let doc = store.apply(
        &base,
        &[
            CanvasAction::Text {
                at: [0., 0.],
                text: source.into(),
            },
            CanvasAction::Text {
                at: [300., 0.],
                text: "Café ☀\u{fe0f}".into(),
            },
        ],
    )?;
    CancellationToken::new().with_scope(|scope| {
        let png = dir.path().join("complete.png");
        let receipt = store.export(
            &doc,
            &png,
            CanvasExportOptions {
                embed_scene: true,
                ..Default::default()
            },
            &scope,
        )?;
        assert!(receipt.warnings.iter().any(|s| s.contains("U+10FFFD")));
        assert!(store.import(&png)?.document.same_content(&doc.document));

        let svg = dir.path().join("complete.svg");
        let receipt = store.export(&doc, &svg, CanvasExportOptions::default(), &scope)?;
        assert!(!receipt.warnings.iter().any(|s| s.contains("U+10FFFD")));
        assert!(fs::read_to_string(svg)?.contains(source));

        let all = doc
            .document
            .apply(&[CanvasAction::Select { ids: vec![] }])?;
        let Err(error) = store.assets().clipboard_image(&all, &scope) else {
            panic!("Copy would silently substitute text");
        };
        assert!(error.to_string().contains("U+10FFFD"));
        store.assets().clipboard_image(&doc.document, &scope)?;

        // The variation selector has no visible glyph. The unselected
        // code point must not leak into the selection's export warning.
        let area = CanvasExportOptions {
            region: CanvasExportRegion::Selection,
            ..Default::default()
        };
        let receipt = store.export(&doc, &dir.path().join("selected.png"), area, &scope)?;
        assert!(!receipt.warnings.iter().any(|s| s.contains("U+")));
        Ok(())
    })
}

#[test]
fn han_raster_uses_an_available_local_outline_or_reports_the_missing_character() -> Result<()> {
    use crate::CanvasFallbackFont;
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    CancellationToken::new().with_scope(|scope| {
        let draw = |value: &str| {
            let doc = blank.apply(&[CanvasAction::Text {
                at: [0., 0.],
                text: value.into(),
            }])?;
            assets.clipboard_image(&doc, &scope)
        };
        assert!(!CanvasFallbackFont::needed("Café 🚀"));
        assert!(CanvasFallbackFont::needed("春"));
        if CanvasFallbackFont::load().is_some() {
            let han = draw("春")?;
            assert!(han.bytes() != draw("?")?.bytes());
            assert!(han.bytes().as_chunks::<4>().0.iter().any(|p| p[0] < 100));
        } else {
            let Err(error) = draw("春") else {
                panic!("Missing host font")
            };
            assert!(error.to_string().contains("U+6625"));
        }
        Ok(())
    })
}

#[test]
fn emoji_variation_selectors_do_not_add_an_extra_question_mark() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    CancellationToken::new().with_scope(|scope| {
        let render = |value: &str| {
            let doc = blank.apply(&[CanvasAction::Text {
                at: [0., 0.],
                text: value.into(),
            }])?;
            assets.clipboard_image(&doc, &scope)
        };
        let text = render("☀")?;
        let emoji = render("☀\u{fe0f}")?;
        assert_eq!(text.size(), emoji.size());
        assert!(text.bytes() == emoji.bytes());
        Ok(())
    })
}

#[test]
fn flattened_views_and_embedded_exports_have_distinct_contents() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("library"));
    let base = store.create("Exports".parse()?, None, CanvasScene::blank()?)?;
    let doc = store.apply(
        &base,
        &[
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([8., 8.], [120., 60.]),
            },
            CanvasAction::Style {
                stroke: None,
                fill: Some("#00ff44".into()),
                pattern: None,
                rounded: None,
                weight: None,
                opacity: None,
            },
            CanvasAction::Text {
                at: [10., 66.],
                text: "α <script> & hello".into(),
            },
            CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points: vec![[150., 10.], [190., 99.], [310., 17.]],
                curved: true,
                bind: false,
            },
            CanvasAction::Text {
                at: [900., 66.],
                text: "Outside".into(),
            },
            CanvasAction::View {
                viewport: CanvasViewport {
                    center: [160., 60.],
                    size: [320., 120.],
                    zoom: 1.,
                },
            },
        ],
    )?;
    for ext in ["png", "svg"] {
        for embed in [false, true] {
            let dest = dir.path().join(format!("view-{embed}.{ext}"));
            let options = CanvasExportOptions {
                embed_scene: embed,
                region: CanvasExportRegion::View,
                scale: Some(1.5),
                ..Default::default()
            };
            CancellationToken::new()
                .with_scope(|scope| store.export(&doc, &dest, options, &scope))?;
            let bytes = fs::read(&dest)?;
            let payload = if ext == "png" {
                let (image, _) = CanvasRaster::decode(&bytes)?;
                assert_eq!(image.size(), [480, 180]);
                let pixel = 4 * (30 * 480 + 70);
                assert_eq!(image.bytes()[pixel..pixel + 4], [0, 255, 68, 255]);
                assert!(
                    image.bytes()[100 * 480 * 4..]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[0] < 170)
                );
                EmbeddedScene::from_png(Cursor::new(&bytes))?
            } else {
                let svg = std::str::from_utf8(&bytes)?;
                assert!(svg.contains("α &lt;script&gt; &amp; hello"));
                assert!(!svg.contains("<script>") && !svg.contains("Outside"));
                CanvasRaster::tree(&bytes)?;
                EmbeddedScene::from_svg(svg)?
            };
            assert_eq!(payload.is_some(), embed);
            if embed {
                let copy = store.import(&dest)?;
                assert!(copy.document.same_content(&doc.document));
            } else {
                assert!(store.import(&dest).is_err());
            }
        }
    }
    Ok(())
}

#[test]
fn cropped_mirrored_image_uses_original_pixels_and_preserves_the_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("library"));
    let base = store.create("Image test".parse()?, None, CanvasScene::blank()?)?;
    let mut pixels = vec![0; 40 * 10 * 4];
    for (n, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        px.copy_from_slice(&[if n % 40 < 20 { 250 } else { 0 }, 32, 76, 255]);
    }
    let source = CanvasRaster::from_rgba(40, 10, pixels)?;
    let stored = CanvasImage::paste(&store.assets(), &source)?;
    let mut scene = stored
        .place(&base.document, [0., 0.], Some(20.0.try_into()?))?
        .scene()
        .clone();
    let fields = scene.elements[0].make_mut();
    set(fields, "scale", &[-1, 1])?;
    set(fields, "height", &10)?;
    set(fields, "y", &-5)?;
    let mut crop = SceneFields::new();
    for (key, value) in [
        ("naturalWidth", 40),
        ("naturalHeight", 10),
        ("x", 10),
        ("y", 0),
        ("width", 20),
        ("height", 10),
    ] {
        set(&mut crop, key, &value)?;
    }
    set(fields, "crop", &crop)?;
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            center: [0., 0.],
            size: [20., 10.],
            zoom: 1.,
        },
    }])?;
    let doc = store.commit(&base, doc, "Crop")?;
    let dest = dir.path().join("crop.png");
    CancellationToken::new().with_scope(|scope| {
        store.export(
            &doc,
            &dest,
            CanvasExportOptions {
                embed_scene: true,
                region: CanvasExportRegion::View,
                ..Default::default()
            },
            &scope,
        )
    })?;
    let (result, _) = CanvasRaster::decode(&fs::read(&dest)?)?;
    assert_eq!(result.size(), [20, 10]);
    assert_eq!(&result.bytes()[0..4], &[0, 32, 76, 255]);
    assert_eq!(&result.bytes()[76..80], &[250, 32, 76, 255]);
    let copy = store.import(&dest)?;
    assert!(copy.document.same_content(&doc.document));
    assert_eq!(store.assets().read(stored.digest())?, source.png()?);
    Ok(())
}

/// Compare PNG output with the actual flattened SVG render. This resolver
/// accepts the self-contained data URLs emitted by our writer and cannot
/// resolve paths. Production imports still refuse both kinds of references.
fn static_layers(
    assets: &CanvasAssets,
    scene: CanvasScene,
    size: [f64; 2],
) -> Result<(CanvasRaster, usvg::Tree)> {
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            size,
            ..Default::default()
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    let mut svg = Vec::new();
    CancellationToken::new().with_scope(|scope| renderer.svg(&mut svg, &scope))?;
    let tree = usvg::Tree::from_str(
        std::str::from_utf8(&svg)?,
        &usvg::Options {
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_string: Box::new(|_, _| None),
                resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            },
            ..Default::default()
        },
    )?;
    let mut png = Vec::new();
    CancellationToken::new().with_scope(|scope| renderer.png(&mut png, &scope))?;
    Ok((CanvasRaster::decode(&png)?.0, tree))
}

fn static_views(
    assets: &CanvasAssets,
    scene: CanvasScene,
    size: [f64; 2],
) -> Result<[CanvasRaster; 2]> {
    let (png, tree) = static_layers(assets, scene, size)?;
    let [w, h] = png.size();
    let mut pixels = Pixmap::new(w, h).unwrap();
    resvg::render(&tree, Transform::identity(), &mut pixels.as_mut());
    let mut rgba = pixels.take();
    CanvasRaster::unpremultiply(&mut rgba);
    Ok([png, CanvasRaster::from_rgba(w, h, rgba)?])
}

#[test]
fn patterned_strokes_agree_in_excalidraw_png_and_svg() -> Result<()> {
    use crate::ExcalidrawStrokeStyle;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let style = |pattern, fill| CanvasAction::Style {
        pattern: Some(pattern),
        stroke: Some("#12283e".into()),
        weight: Some(2.),
        fill,
        rounded: Some(true),
        opacity: None,
    };
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Path {
            kind: CanvasElementKind::Line,
            points: vec![[-72., -18.], [72., -18.]],
            curved: false,
            bind: false,
        },
        style(ExcalidrawStrokeStyle::Dashed, None),
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([-59., -4.], [59., 24.]),
        },
        style(ExcalidrawStrokeStyle::Dotted, Some("#fdf0dc".into())),
    ])?;
    let wire = doc.scene().excalidraw_json(&assets)?;
    let restored = CanvasScene::import_excalidraw(&wire, &assets)?;
    assert_eq!(
        CanvasDocument::open(restored.clone())?.drawing(),
        doc.drawing()
    );
    for pixels in static_views(&assets, restored, [200., 80.])? {
        // A two-unit stroke has an eight-unit dash and a ten-unit gap.
        for x in [32, 50, 68, 86] {
            assert!(pixel(&pixels, x, 22)[0] < 65, "dash at {x}");
            assert_eq!(pixel(&pixels, x + 9, 22), [255; 4], "gap after {x}");
        }
        // Dots around the rounded box leave its fill intact.
        assert!(pixel(&pixels, 49, 36)[0] < 100);
        assert!(pixel(&pixels, 53, 36)[0] > 230);
        assert!(pixel(&pixels, 58, 36)[0] < 100);
        assert_eq!(pixel(&pixels, 70, 48), [253, 240, 220, 255]);
    }
    Ok(())
}

#[test]
fn thick_rotated_strokes_keep_one_opacity_across_corners_and_join_closed_outlines() -> Result<()> {
    use crate::ExcalidrawStrokeStyle;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    for kind in [CanvasElementKind::Line, CanvasElementKind::Freedraw] {
        let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Path {
                kind,
                points: vec![[-52., -52.], [0., -52.], [0., 52.]],
                curved: false,
                bind: false,
            },
            CanvasAction::Style {
                stroke: Some("#000000".into()),
                fill: None,
                weight: Some(8.),
                pattern: Some(ExcalidrawStrokeStyle::Dashed),
                rounded: None,
                opacity: Some(50u8.try_into()?),
            },
        ])?;
        let mut scene = doc.scene().clone();
        set(scene.elements[0].make_mut(), "angle", &FRAC_PI_2)?;
        for raster in static_views(&assets, scene, [180., 180.])? {
            // 52 units to the corner = two full repeats + half a dash.
            for (x, y) in [(116, 68), (116, 116), (113, 116)] {
                assert!(
                    (125..=130).contains(&pixel(&raster, x, y)[0]),
                    "{kind:?} at {x},{y}"
                );
            }
            assert_eq!(pixel(&raster, 116, 80), [255; 4]);
        }

        let view = CanvasRect::between([-80., -80.], [80., 80.]);
        let pattern = CanvasDashPattern::visible(doc.selected().unwrap(), view, 1.).unwrap();
        let mut runs = Vec::new();
        let ring = [[0., 0.], [14., 0.], [14., 12.], [0., 12.], [0., 0.]];
        pattern.runs(&ring, |run| runs.push(run.to_vec()));
        assert_eq!(runs.len(), 2);
        assert!(runs.contains(&vec![[0., 4.], [0., 0.], [8., 0.]]));
    }
    Ok(())
}

#[test]
fn a_translucent_dash_covering_a_tiny_box_has_one_opacity_at_every_corner() -> Result<()> {
    use crate::ExcalidrawStrokeStyle;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    // All four edges fit in one eight-unit dash, ending at the starting corner.
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([-1., -1.], [1., 1.]),
        },
        CanvasAction::Style {
            stroke: Some("#000000".into()),
            fill: Some("transparent".into()),
            weight: Some(2.),
            pattern: Some(ExcalidrawStrokeStyle::Dashed),
            rounded: Some(false),
            opacity: Some(50u8.try_into()?),
        },
    ])?;
    for raster in static_views(&assets, doc.scene().clone(), [12., 12.])? {
        for (x, y) in [(5, 5), (5, 6), (6, 6), (6, 5)] {
            assert!(
                (125..=130).contains(&pixel(&raster, x, y)[0]),
                "corner at {x},{y}"
            );
        }
        assert_eq!(pixel(&raster, 2, 2), [255; 4]);
    }
    Ok(())
}

#[test]
fn long_hidden_spans_preserve_dash_phase_without_tessellating_the_whole_path() -> Result<()> {
    use crate::ExcalidrawStrokeStyle;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    // Two million dashes plus a five-unit offset, including a repeated
    // point and an offscreen bend before this viewport.
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Path {
            kind: CanvasElementKind::Line,
            points: vec![
                [-18_000_000., -5.],
                [-18_000_000., 0.],
                [-18_000_000., 0.],
                [18_000_000., 0.],
            ],
            curved: false,
            bind: false,
        },
        CanvasAction::Style {
            pattern: Some(ExcalidrawStrokeStyle::Dashed),
            stroke: None,
            fill: None,
            weight: Some(2.),
            opacity: None,
            rounded: None,
        },
    ])?;
    let item = doc.selected().unwrap();
    let view = CanvasRect::between([-100., -40.], [100., 40.]);
    let pattern = CanvasDashPattern::visible(item, view, 1.).unwrap();
    let mut pieces = Vec::new();
    pattern.runs(&item.path(), |run| pieces.push(run.to_vec()));
    assert!((10..=13).contains(&pieces.len()));
    assert!(pieces.contains(&vec![[-5., 0.], [3., 0.]]));
    assert!(CanvasDashPattern::visible(item, view, 0.01).is_none());
    let unrepresentable = CanvasRect::between([0., 0.], [1e100, 80.]);
    assert!(CanvasDashPattern::visible(item, unrepresentable, 1.).is_none());
    let (pixels, _) = static_layers(&assets, doc.scene().clone(), [200., 80.])?;
    assert!(pixel(&pixels, 100, 40)[0] < 80);
    assert_eq!(pixel(&pixels, 108, 40), [255; 4]);
    Ok(())
}

#[test]
fn semantic_image_crop_and_pan_agree_in_png_and_svg() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let colors = [
        [240, 0, 0, 255],
        [0, 240, 0, 255],
        [0, 0, 240, 255],
        [240, 240, 0, 255],
    ];
    let bytes = (0..64 * 32).flat_map(|i| colors[(i % 64) / 16]).collect();
    let source = CanvasRaster::from_rgba(64, 32, bytes)?;
    let doc = CanvasImage::paste(&assets, &source)?.place(
        &CanvasDocument::open(CanvasScene::blank()?)?,
        [0., 0.],
        Some(64.0.try_into()?),
    )?;
    let edits = facet_json::from_str::<Vec<CanvasAction>>(
        r#"[
        {"op":"crop","bounds":{"x":16,"y":0,"width":32,"height":32}},
        {"op":"pan_crop","origin":[8,0]},
        {"op":"flip_image","axis":"horizontal"}
    ]"#,
    )?;
    let edited = assets.prepare_edit(&doc, &edits, None)?;
    let (png, tree) = static_layers(&assets, edited.scene().clone(), [48., 48.])?;
    assert_eq!(pixel(&png, 4, 24), [255; 4]);
    assert_eq!(pixel(&png, 12, 24), colors[2]);
    assert_eq!(pixel(&png, 24, 24), colors[1]);
    assert_eq!(pixel(&png, 36, 24), colors[0]);
    assert_eq!(pixel(&png, 44, 24), [255; 4]);

    // CT's resvg build deliberately omits raster rendering. Inspect the
    // parsed SVG image, its absolute transform and enclosing clip instead.
    fn image_layer(group: &usvg::Group) -> Option<(&usvg::Image, Option<Rect>)> {
        for node in group.children() {
            let child = match node {
                usvg::Node::Image(image) => Some((image.as_ref(), None)),
                usvg::Node::Group(inner) => image_layer(inner),
                _ => None,
            };
            if let Some((image, clip)) = child {
                let clip = clip.or_else(|| {
                    let mask = group.clip_path()?;
                    mask.root()
                        .children()
                        .first()?
                        .bounding_box()
                        .transform(mask.transform().post_concat(group.abs_transform()))
                });
                return Some((image, clip));
            }
        }
        None
    }
    let (image, clip) = image_layer(tree.root()).unwrap();
    let usvg::ImageKind::PNG(data) = image.kind() else {
        panic!("Expected a PNG source")
    };
    assert_eq!(**data, source.png()?);
    assert_eq!(clip, Rect::from_xywh(8., 8., 32., 32.));
    assert_eq!(
        image.abs_transform(),
        Transform::from_row(-1., 0., 0., 1., 48., 8.)
    );
    Ok(())
}

fn striped_vector(assets: &CanvasAssets, bounds: CanvasRect) -> Result<CanvasScene> {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="12000">
        <rect width="32" height="6000" fill="#ff0000"/>
        <rect y="6000" width="32" height="6000" fill="#0000ff"/>
    </svg>"##;
    let vector = CanvasImage::vector(assets, svg)?;
    let mut scene = CanvasScene::blank()?;
    let image = scene.image_record(*vector.digest(), CanvasImageMime::Svg, None, bounds)?;
    scene.elements.push(image.into());
    Ok(scene)
}

fn pixel(image: &CanvasRaster, x: usize, y: usize) -> [u8; 4] {
    let index = y * image.size()[0] as usize + x;
    image.bytes().as_chunks::<4>().0[index]
}

#[test]
fn bowed_segment_remains_pickable_and_visible_beyond_the_vertices() -> Result<()> {
    // Only the middle of the curved span crosses this tiny view. All
    // vertices, including their stroke margins, are well outside it.
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Path {
            kind: CanvasElementKind::Line,
            points: vec![[-400., -900.], [-400., -100.], [400., -100.], [400., -900.]],
            curved: true,
            bind: false,
        },
        CanvasAction::Style {
            stroke: Some("#6741d9".into()),
            weight: Some(6.),
            fill: None,
            pattern: None,
            rounded: None,
            opacity: None,
        },
    ])?;
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let item = doc.selected().unwrap();
    assert!(item.hit([0., 0.], 0.));
    let [png, svg] = static_views(&assets, doc.scene().clone(), [40., 24.])?;
    for image in [png, svg] {
        assert_eq!(pixel(&image, 20, 12), [103, 65, 217, 255]);
        assert_eq!(pixel(&image, 20, 1), [255; 4]);
    }
    let fit = CanvasExportOptions::default().output_view(&doc)?;
    assert!(fit.bounds().contains([0., 0.]));
    assert_eq!(doc.drawing().hit([0., 0.], 1.), Some(item));
    let mut raw = doc.scene().clone();
    set(raw.elements[0].make_mut(), "angle", &FRAC_PI_2)?;
    let rotated = CanvasDocument::open(raw)?;
    let turned = &rotated.drawing().elements[0];
    let at = turned.rotate([0., 0.], false);
    assert_eq!(rotated.drawing().hit(at, 1.), Some(turned));
    assert!(turned.path().iter().all(|&point| {
        turned
            .visible_bounds()
            .contains(turned.rotate(point, false))
    }));
    Ok(())
}

#[test]
fn a_tall_vector_only_needs_the_visible_strip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("library")).assets();
    let scene = striped_vector(&assets, CanvasRect::between([-16., -6000.], [16., 6000.]))?;
    for image in static_views(&assets, scene, [48., 32.])? {
        assert_eq!(pixel(&image, 24, 5), [255, 0, 0, 255]);
        assert_eq!(pixel(&image, 24, 25), [0, 0, 255, 255]);
        assert_eq!(pixel(&image, 0, 0), [255; 4]);
    }
    Ok(())
}

#[test]
fn a_rotated_mirrored_vector_clips_to_an_asymmetric_crop() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("library")).assets();
    let mut scene = striped_vector(&assets, CanvasRect::between([-16., -12.], [16., 12.]))?;
    let item = scene.elements[0].make_mut();
    let mut crop = SceneFields::new();
    for (key, value) in [
        ("naturalWidth", 32),
        ("naturalHeight", 12000),
        ("x", 0),
        ("y", 5994),
        ("width", 32),
        ("height", 24),
    ] {
        set(&mut crop, key, &value)?;
    }
    set(item, "crop", &crop)?;
    set(item, "scale", &[1, -1])?;
    set(item, "angle", &FRAC_PI_2)?;
    set(item, "opacity", &50)?;
    for image in static_views(&assets, scene, [48., 40.])? {
        // 6 red columns then 18 blue ones. The surrounding white includes
        // pixels which would contain the original if the crop were ignored.
        for x in [5, 10, 37, 42] {
            assert_eq!(pixel(&image, x, 20), [255; 4]);
        }
        for x in [13, 16] {
            assert!(matches!(
                pixel(&image, x, 20),
                [255, 126..=129, 126..=129, 255]
            ));
        }
        for x in [19, 34] {
            assert!(matches!(
                pixel(&image, x, 20),
                [126..=129, 126..=129, 255, 255]
            ));
        }
    }
    Ok(())
}

#[test]
fn a_rotated_layer_ending_on_a_strip_boundary_is_not_read_again() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut scene = striped_vector(&assets, CanvasRect::between([-8., -4.], [8., 4.]))?;
    set(scene.elements[0].make_mut(), "angle", &FRAC_PI_2)?;
    let doc = CanvasDocument::open(scene)?;
    let end = doc.drawing().elements[0].visible_bounds().end()[1];
    let doc = doc.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            center: [0., end],
            size: [32., 32.],
            ..Default::default()
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    for height in [1, 2, 4, 8, 16] {
        let mut out = Vec::new();
        renderer.source_reads.set(0);
        CancellationToken::new()
            .with_scope(|scope| renderer.write_png(&mut out, height, 4096, &scope))?;
        let image = CanvasRaster::decode(&out)?.0;
        assert_eq!(pixel(&image, 16, 26), [255; 4]);
        assert_ne!(pixel(&image, 16, 6), [255; 4]);
        assert_eq!(renderer.source_reads.get(), 1, "Band height {height}");
    }
    Ok(())
}

#[test]
fn fractional_coordinates_do_not_reopen_an_aligned_png_at_the_next_band() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut scene = CanvasScene::blank()?;
    let rgba = [94, 80, 140, 255];
    let pixels = CanvasRaster::from_rgba(11, 11, rgba.repeat(11 * 11))?;
    let image = CanvasImage::paste(&assets, &pixels)?;
    // In world coordinates the bottom is 1.2000000000000002. The PNG
    // contains exactly eleven rows starting at pixel one.
    let record = scene.image_record(
        *image.digest(),
        CanvasImageMime::Png,
        Some(image.size()),
        CanvasRect {
            x: 0.1,
            y: 0.1,
            width: 1.1,
            height: 1.1,
        },
    )?;
    scene.elements.push(record.into());
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            size: [20., 20.],
            center: [1., 1.],
            zoom: 10.,
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    for height in [1, 2, 3, 6, 12] {
        renderer.source_reads.set(0);
        let mut out = Vec::new();
        CancellationToken::new()
            .with_scope(|scope| renderer.write_png(&mut out, height, 1024 * 1024, &scope))?;
        assert_eq!(renderer.source_reads.get(), 1, "Band height {height}");
        let drawing = CanvasRaster::decode(&out)?.0;
        assert_eq!(pixel(&drawing, 1, 1), rgba);
        assert_eq!(pixel(&drawing, 11, 11), rgba);
        assert_eq!(pixel(&drawing, 11, 12), [255; 4]);
    }
    Ok(())
}

#[test]
fn collapsed_imported_images_draw_no_pixels_and_survive_editable_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    for [width, height] in [[0., 12.], [8., 0.], [0., 0.], [1e-80, 12.]] {
        let scene = striped_vector(
            &assets,
            CanvasRect {
                x: 0.,
                y: 0.,
                width,
                height,
            },
        )?;
        let doc = CanvasDocument::open(scene)?;
        let renderer = CanvasRender::new(
            &doc,
            &assets,
            CanvasExportOptions {
                embed_scene: true,
                ..Default::default()
            },
        )?;
        let mut png = Vec::new();
        CancellationToken::new().with_scope(|scope| renderer.png(&mut png, &scope))?;
        let image = CanvasRaster::decode(&png)?.0;
        assert!(image.bytes().iter().all(|&v| v == 255));
        let mut svg = Vec::new();
        CancellationToken::new().with_scope(|scope| renderer.svg(&mut svg, &scope))?;
        assert!(!std::str::from_utf8(&svg)?.contains("<image "));
        assert_eq!(renderer.source_reads.get(), 0);
        for payload in [
            EmbeddedScene::from_png(Cursor::new(&png))?,
            EmbeddedScene::from_svg(std::str::from_utf8(&svg)?)?,
        ] {
            let restored = CanvasScene::import_excalidraw(&payload.unwrap(), &assets)?;
            assert!(CanvasDocument::open(restored)?.same_content(&doc));
        }
    }
    Ok(())
}

#[test]
fn bound_shape_and_arrow_labels_keep_their_centers_in_both_renderers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: CanvasRect::between([20., 20.], [200., 90.]),
        },
        CanvasAction::Label { text: "CT".into() },
        CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[20., 150.], [200., 150.]],
            curved: false,
            bind: false,
        },
        CanvasAction::Label { text: "CT".into() },
        CanvasAction::View {
            viewport: CanvasViewport {
                size: [220., 200.],
                center: [110., 100.],
                zoom: 1.,
            },
        },
    ])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    let mut svg = Vec::new();
    CancellationToken::new().with_scope(|scope| renderer.svg(&mut svg, &scope))?;
    let svg = std::str::from_utf8(&svg)?;
    let labels = svg
        .lines()
        .filter(|line| line.contains(">CT</text>"))
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), 2);
    for label in labels {
        assert!(
            label.contains(r#"text-anchor="middle""#) && label.contains(r#" x="110""#),
            "{label}"
        );
    }
    let mut png = Vec::new();
    CancellationToken::new().with_scope(|scope| renderer.png(&mut png, &scope))?;
    let image = CanvasRaster::decode(&png)?.0;
    for y in [55usize, 150] {
        // Stay away from the horizontal line itself.
        for half in [94..110, 110..126] {
            assert!(
                (y - 10..y - 2).any(|row| half.clone().any(|x| pixel(&image, x, row)[0] < 128))
            );
        }
    }
    Ok(())
}

#[test]
fn native_png_rows_match_the_compositor_across_bands_and_clipped_edges() -> Result<()> {
    use crate::canvas::canvas_png_palette::CanvasPngPalette;
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("library")).assets();
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    for (i, center) in [[-4., -4.], [4., 4.]].into_iter().enumerate() {
        let mut raw = Vec::new();
        for y in 0..16 {
            for x in 0..24 {
                let alpha = if y % 3 == 0 {
                    255
                } else {
                    [0, 37, 127, 183, 255][x % 5]
                };
                raw.extend_from_slice(&[(x * 9) as u8, (y % 5) * 13, 42 + (i as u8) * 97, alpha]);
            }
        }
        let source = CanvasRaster::from_rgba(24, 16, raw)?;
        let encoded = if i == 0 {
            source.png()?
        } else {
            CanvasPngPalette::encode(&source)?.unwrap()
        };
        let image = CanvasImage::save(&assets, &source, &encoded, CanvasImageMime::Png)?;
        doc = image.place(&doc, center, Some(24.0.try_into()?))?;
        let item = doc.selected().unwrap();
        assert!(matches!(
            CanvasPngLayer::open(encoded, false, item, item.bounds, 1024 * 1024)?,
            CanvasPngLayer::Rows(_)
        ));
    }
    let doc = doc.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            size: [26., 18.],
            ..Default::default()
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    let draw = |height, budget| -> Result<(CanvasRaster, usize)> {
        renderer.source_reads.set(0);
        let mut out = Vec::new();
        CancellationToken::new()
            .with_scope(|scope| renderer.write_png(&mut out, height, budget, &scope))?;
        Ok((CanvasRaster::decode(&out)?.0, renderer.source_reads.get()))
    };
    let (reference, fallback) = draw(3, 0)?;
    assert!(fallback > 2);
    for height in [1, 2, 3, 5, 13, 18] {
        let (actual, reads) = draw(height, 1024 * 1024)?;
        assert_eq!(reads, 2, "band height {height}");
        assert_eq!(actual.size(), reference.size());
        for y in 0..18 {
            for x in 0..26 {
                assert_eq!(
                    pixel(&actual, x, y),
                    pixel(&reference, x, y),
                    "at ({x},{y}) with band height {height}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn transformed_images_share_the_reader_budget_across_png_strips() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut scene = striped_vector(&assets, CanvasRect::between([-16., -8.], [16., 8.]))?;
    for (index, y) in [-32., 32.].into_iter().enumerate() {
        let pixels =
            CanvasRaster::from_rgba(40, 24, [16, (index * 128) as u8, 207, 235].repeat(40 * 24))?;
        let mut item = scene.image_record(
            assets.store(&pixels.png()?)?,
            CanvasImageMime::Png,
            Some(pixels.size()),
            CanvasRect::between([-12., y - 7.], [12., y + 7.]),
        )?;
        let mut crop = SceneFields::new();
        for (key, val) in [
            ("naturalWidth", 40),
            ("naturalHeight", 24),
            ("x", 3),
            ("y", 3),
            ("width", 32),
            ("height", 18),
        ] {
            set(&mut crop, key, &val)?;
        }
        set(&mut item, "crop", &crop)?;
        set(&mut item, "opacity", &75)?;
        set(&mut item, "angle", &0.23)?;
        set(&mut item, "scale", &[-1, 1])?;
        scene.elements.push(item.into());
    }
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            size: [48., 96.],
            ..Default::default()
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    let draw = |height, budget| -> Result<(Vec<u8>, usize)> {
        renderer.source_reads.set(0);
        let mut out = Vec::new();
        CancellationToken::new()
            .with_scope(|scope| renderer.write_png(&mut out, height, budget, &scope))?;
        Ok((out, renderer.source_reads.get()))
    };
    for height in [1, 3, 8, 11] {
        let (expected, uncached) = draw(height, 0)?;
        assert!(uncached > 3);
        // One processed bitmap fits, but not both. Release its reservation
        // when a strip passes the bottom of the rotated image.
        let (cached, reads) = draw(height, 1536)?;
        assert_eq!(cached, expected);
        assert_eq!(reads, 3, "band height {height}");
    }
    Ok(())
}

#[test]
#[ignore = "Measures repeated compositing of a transformed synthetic 4K screenshot"]
fn measure_transformed_4k_export() -> Result<()> {
    use std::time::Instant;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut raw = Vec::with_capacity(3840 * 2160 * 4);
    for y in 0..2160 {
        for x in 0..3840 {
            raw.extend_from_slice(&[(x / 16) as u8, (y / 9) as u8, (x / 32 + y / 24) as u8, 255]);
        }
    }
    let pixels = CanvasRaster::from_rgba(3840, 2160, raw)?;
    let mut scene = CanvasScene::blank()?;
    let mut item = scene.image_record(
        assets.store(&pixels.png()?)?,
        CanvasImageMime::Png,
        Some(pixels.size()),
        CanvasRect::between([-1920., -1080.], [1920., 1080.]),
    )?;
    set(&mut item, "angle", &0.061)?;
    set(&mut item, "opacity", &83)?;
    scene.elements.push(item.into());
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            size: [4096., 2560.],
            ..Default::default()
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    let draw = |bytes| -> Result<(blake3::Hash, usize)> {
        let mut output = blake3::Hasher::new();
        renderer.source_reads.set(0);
        let start = Instant::now();
        // The same strip height as a 32,768 px wide export, without
        // benchmarking 28,672 columns of empty space.
        CancellationToken::new()
            .with_scope(|scope| renderer.write_png(&mut output, 128, bytes, &scope))?;
        let reads = renderer.source_reads.get();
        eprintln!(
            "Retained bytes {bytes}, source reads {reads}, elapsed {:?}",
            start.elapsed()
        );
        Ok((output.finalize(), reads))
    };
    let (control, repeated) = draw(0)?;
    let (cached, reads) = draw(64 * 1024 * 1024)?;
    assert_eq!(control, cached);
    assert!(repeated > 1);
    assert_eq!(reads, 1);
    Ok(())
}

#[test]
fn streaming_a_clipped_png_still_detects_a_truncated_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("library")).assets();
    let mut bytes = CanvasRaster::from_rgba(32, 64, [83, 42, 8, 255].repeat(32 * 64))?.png()?;
    bytes.truncate(bytes.len() - 12);
    let mut scene = CanvasScene::blank()?;
    let image = scene.image_record(
        assets.store(&bytes)?,
        CanvasImageMime::Png,
        None,
        CanvasRect::between([-16., -8.], [16., 56.]),
    )?;
    scene.elements.push(image.into());
    let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            size: [12., 8.],
            ..Default::default()
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    assert!(
        CancellationToken::new()
            .with_scope(|scope| renderer.write_png(Vec::new(), 2, 1024 * 1024, &scope))
            .is_err()
    );
    assert_eq!(renderer.source_reads.get(), 1);
    Ok(())
}

#[test]
fn cancellation_after_png_data_stops_before_the_next_image_is_opened() -> Result<()> {
    use teamy_cancellation::CancellationError;

    struct CancelOnData<'a> {
        scope: &'a CancellationScope,
        sent: usize,
    }

    impl Write for CancelOnData<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let old = self.sent;
            self.sent += buf.len();
            if old < 65536 && self.sent >= 65536 {
                self.scope.request_cancel("Stop after streaming PNG data");
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    // Use a noisy first image so the encoder flushes a chunk well before
    // the lower image is visible. The sink itself never returns an error.
    let mut color = 0x6574_6361_u32;
    let mut pixels = Vec::with_capacity(384 * 384 * 4);
    for _ in 0..384 * 384 {
        color = color.wrapping_mul(1664525).wrapping_add(1013904223);
        let [_, r, g, b] = color.to_le_bytes();
        pixels.extend_from_slice(&[r, g, b, 255]);
    }
    let first = CanvasRaster::from_rgba(384, 384, pixels)?;
    let last = CanvasRaster::from_rgba(384, 384, [10, 20, 30, 255].repeat(384 * 384))?;
    for (image, y) in [(&first, -192.), (&last, 192.)] {
        doc = CanvasImage::paste(&assets, image)?.place(&doc, [0., y], Some(384.0.try_into()?))?;
    }
    let doc = doc.apply(&[CanvasAction::View {
        viewport: CanvasViewport {
            size: [384., 768.],
            ..Default::default()
        },
    }])?;
    let renderer = CanvasRender::new(
        &doc,
        &assets,
        CanvasExportOptions {
            region: CanvasExportRegion::View,
            ..Default::default()
        },
    )?;
    let error = CancellationToken::new()
        .with_scope(|scope| {
            let mut sink = CancelOnData {
                scope: &scope,
                sent: 0,
            };
            let result = renderer.write_png(&mut sink, 32, 1024 * 1024, &scope);
            assert!(sink.sent >= 65536);
            result
        })
        .unwrap_err();
    assert!(
        error.downcast_ref::<CancellationError>().is_some(),
        "{error:#}"
    );
    assert_eq!(renderer.source_reads.get(), 1);
    Ok(())
}

#[test]
fn buffered_svg_reports_a_short_destination() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("library")).assets();
    let doc = CanvasDocument::open(CanvasScene::blank()?)?;
    let renderer = CanvasRender::new(&doc, &assets, CanvasExportOptions::default())?;
    let mut small = [0u8; 64];
    assert!(
        CancellationToken::new()
            .with_scope(|scope| renderer.svg(&mut small[..], &scope))
            .is_err()
    );
    assert!(small.starts_with(b"<svg"));
    Ok(())
}

#[test]
fn invalid_background_falls_back_to_white_and_translucent_color_survives() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("library")).assets();
    for (color, expected) in [("not-a-color", [255; 4]), ("#ff000080", [255, 0, 0, 128])] {
        let mut scene = CanvasScene::blank()?;
        let mut app = SceneFields::new();
        set(&mut app, "viewBackgroundColor", &color)?;
        set(&mut scene.header, "appState", &app)?;
        let projection = CanvasDocument::open(scene.clone())?;
        assert_eq!(projection.scene().header, scene.header);
        let warned = projection
            .drawing()
            .warnings
            .iter()
            .any(|w| w.contains("viewBackgroundColor"));
        assert_eq!(warned, color == "not-a-color");
        for image in static_views(&assets, scene, [32., 32.])? {
            assert_eq!(pixel(&image, 8, 8), expected);
        }
    }
    Ok(())
}

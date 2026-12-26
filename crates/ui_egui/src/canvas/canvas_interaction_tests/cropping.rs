use super::*;
use cloud_terrastodon_excalidraw::CanvasImageCrop;
use cloud_terrastodon_excalidraw::CanvasRect;

async fn screenshot(scope: &CancellationScope, store: CanvasStore) -> Result<Drawing> {
    let mut canvas = Drawing::new(scope, store)?;
    canvas.editor.paste_from(&canvas.worker, [0., 0.], || {
        CanvasRaster::from_rgba(320, 160, [45, 125, 75, 255].repeat(320 * 160))
    });
    canvas.editor.finish(&canvas.worker);
    canvas.drain().await?;
    timeout(Duration::from_secs(10), async {
        loop {
            canvas.frame(Vec::new());
            let doc = &canvas.editor.doc;
            let id = doc.selected().unwrap().file_id.as_deref().unwrap();
            let digest = doc.scene().asset(id).unwrap().digest().unwrap();
            if canvas
                .textures
                .resident(digest)
                .and_then(|level| level.original)
                .is_some()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(4)).await;
        }
    })
    .await?;
    Ok(canvas)
}

fn pixels(canvas: &Drawing) -> CanvasRect {
    CanvasImageCrop::pixels(canvas.editor.doc.selected().unwrap(), [320, 160])
}

#[tokio::test]
async fn window_crop_request_needs_a_raster_and_respects_a_drag() -> Result<()> {
    use crate::canvas::canvas_editor_route::CanvasEditorRoute;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            let original = canvas.editor.doc.clone();
            let revision = canvas.editor.summary.revision.number;
            CanvasEditorRoute::Crop.open(&mut canvas.editor)?;
            canvas.frame(Vec::new());
            assert_eq!(
                canvas.editor.crop_dimensions().as_deref(),
                Some("320 × 160 px")
            );
            CanvasEditorRoute::Zen(true).open(&mut canvas.editor)?;
            canvas.menu_position("Done");
            canvas.menu_position("Crop");
            let p = canvas.area.center() + vec2(160., 0.);
            canvas.pointer(p, PointerButton::Primary, true);
            assert!(
                CanvasEditorRoute::Zen(false)
                    .open(&mut canvas.editor)
                    .is_err()
            );
            canvas.key(Key::Z, Modifiers::ALT);
            assert!(canvas.editor.zen && canvas.editor.crop.is_some());
            assert!(CanvasEditorRoute::Crop.open(&mut canvas.editor).is_err());
            assert!(
                CanvasEditorRoute::Find("wait".into())
                    .open(&mut canvas.editor)
                    .is_err()
            );
            canvas.pointer(p, PointerButton::Primary, false);
            canvas.key(Key::Z, Modifiers::ALT);
            assert!(!canvas.editor.zen && canvas.editor.crop.is_some());
            CanvasEditorRoute::Find("next".into()).open(&mut canvas.editor)?;
            assert!(canvas.editor.crop.is_none() && canvas.editor.find.open);
            canvas.editor.find.dismiss();
            canvas.editor.act(CanvasAction::Select { ids: vec![] });
            assert!(CanvasEditorRoute::Crop.open(&mut canvas.editor).is_err());
            assert!(canvas.editor.doc.same_content(&original));
            assert_eq!(canvas.editor.summary.revision.number, revision);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn double_click_enters_crop_and_drag_release_is_one_undoable_edit() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            let center = canvas.area.center();
            let revision = canvas.editor.summary.revision.number;
            let original = canvas.editor.doc.selected().unwrap().clone();
            canvas.click(center);
            canvas.click(center);
            canvas.frame(Vec::new());
            assert_eq!(
                canvas.editor.crop_dimensions().as_deref(),
                Some("320 × 160 px")
            );
            let primary = PointerButton::Primary;
            let left = canvas.area.center() - vec2(160., 0.);
            let to = left + vec2(80., 0.);
            canvas.pointer(left, primary, true);
            canvas.frame(vec![Event::PointerMoved(to)]);
            assert_eq!(
                canvas.editor.crop_dimensions().as_deref(),
                Some("240 × 160 px")
            );
            assert_eq!(canvas.editor.doc.selected(), Some(&original));
            assert_eq!(canvas.editor.summary.revision.number, revision);
            canvas.pointer(to, primary, false);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision + 1);
            let after = canvas.editor.doc.selected().unwrap().clone();
            assert_eq!(after.bounds, CanvasRect::between([-80., -80.], [160., 80.]));
            assert_eq!(after.uv, [[0.25, 0.], [1., 1.]]);
            assert!(canvas.editor.crop.is_some());
            canvas.key(Key::Escape, Modifiers::NONE);
            assert!(canvas.editor.crop.is_none());
            assert_eq!(canvas.editor.doc.selected(), Some(&after));
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected(), Some(&original));
            canvas.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected(), Some(&after));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn centered_crop_shift_pan_flips_and_reset_keep_the_intended_pixels() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(Vec::new());
            let center = canvas.area.center();
            let right = center + vec2(160., 0.);
            let primary = PointerButton::Primary;
            let mods = Modifiers::ALT | Modifiers::SHIFT;
            canvas.pointer_with(right, primary, true, mods);
            canvas.pointer_with(right - vec2(40., 0.), primary, false, mods);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([40., 20.], [280., 140.])
            );
            let frame = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!(frame.center(), [0., 0.]);
            canvas.pointer_with(center, primary, true, Modifiers::SHIFT);
            canvas.pointer_with(center + vec2(20., -9.), primary, false, Modifiers::SHIFT);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([20., 20.], [260., 140.])
            );
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, frame);
            canvas.key(Key::H, Modifiers::SHIFT);
            canvas.key(Key::V, Modifiers::SHIFT);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().uv,
                [[0.8125, 0.875], [0.0625, 0.125]]
            );
            canvas.drag(center, center + vec2(35., 300.), primary);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([55., 40.], [295., 160.])
            );
            let reset = canvas.menu_position("Reset crop");
            canvas.click(reset);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().uv,
                [[1., 1.], [0., 0.]]
            );
            let done = canvas.menu_position("Done");
            canvas.click(done);
            canvas.drain().await?;
            assert!(canvas.editor.crop.is_none());
            let reopened = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(reopened.document.selected(), canvas.editor.doc.selected());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn restore_one_mirrored_side_cancel_drag_and_click_outside() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            canvas.key(Key::H, Modifiers::SHIFT);
            let crop = canvas.menu_position("Crop");
            canvas.click(crop);
            canvas.frame(Vec::new());
            let center = canvas.area.center();
            let right = center + vec2(160., 0.);
            let primary = PointerButton::Primary;
            canvas.pointer_with(right, primary, true, Modifiers::ALT);
            let handle = right - vec2(40., 0.);
            canvas.pointer_with(handle, primary, false, Modifiers::ALT);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([40., 0.], [280., 160.])
            );
            canvas.click(handle);
            canvas.click(handle);
            assert_eq!(pixels(&canvas), CanvasRect::between([0., 0.], [280., 160.]));
            let before = canvas.editor.doc.clone();
            canvas.pointer(center, primary, true);
            canvas.frame(vec![Event::PointerMoved(center - vec2(160., 0.))]);
            canvas.key(Key::Escape, Modifiers::NONE);
            assert!(canvas.editor.crop.is_some() && canvas.editor.gesture.is_none());
            canvas.pointer(center - vec2(160., 0.), primary, false);
            assert!(canvas.editor.doc.same_content(&before));
            canvas.click(center - vec2(200., 0.));
            assert!(canvas.editor.crop.is_none());
            assert_eq!(canvas.editor.doc.selection, before.selection);
            canvas.drain().await?;
            Ok(())
        })
        .await
}

#[tokio::test]
async fn opening_a_hidden_selection_reveals_it_once_and_reports_pending_operations() -> Result<()> {
    use crate::canvas::canvas_editor_route::CanvasEditorRoute;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            let revision = canvas.editor.summary.revision.number;
            let mut hidden = canvas.editor.doc.viewport;
            hidden.center = [8000., 1200.];
            canvas.editor.view(hidden);
            canvas.textures = CanvasTextures::default();
            canvas.frame(Vec::new());
            assert_eq!(canvas.textures.requests(), 0);
            canvas.editor.busy = true;
            let busy = CanvasEditorRoute::Crop
                .open(&mut canvas.editor)
                .unwrap_err();
            assert!(busy.to_string().contains("pending"));
            canvas.editor.busy = false;
            canvas.editor.conflict = Some("Head changed".into());
            let conflict = CanvasEditorRoute::Crop
                .open(&mut canvas.editor)
                .unwrap_err();
            assert!(conflict.to_string().contains("conflict"));
            assert!(canvas.editor.crop.is_none());
            assert_eq!(canvas.editor.doc.viewport, hidden);
            canvas.editor.conflict = None;
            CanvasEditorRoute::Crop.open(&mut canvas.editor)?;
            timeout(Duration::from_secs(10), async {
                loop {
                    canvas.frame(Vec::new());
                    if canvas.editor.crop_dimensions().is_some() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(4)).await;
                }
            })
            .await?;
            assert!(canvas.editor.doc.viewport.bounds().contains([0., 0.]));
            canvas.editor.view(hidden);
            canvas.frame(Vec::new());
            // The crop toolbar changes the available height. Panning and
            // zooming in this mode must still be under the user's control.
            assert_eq!(canvas.editor.doc.viewport.center, hidden.center);
            assert_eq!(canvas.editor.doc.viewport.zoom, hidden.zoom);
            assert!(canvas.editor.crop.is_some());
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn crop_from_a_large_saved_view_waits_for_the_actual_editor_layout_before_revealing()
-> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            canvas.textures = CanvasTextures::default();
            let mut saved = canvas.editor.doc.viewport;
            saved.center = [520., 0.];
            saved.size = [1500., 800.];
            canvas.editor.view(saved);
            assert!(saved.bounds().contains([0., 0.]));
            // A command can open the saved drawing directly in crop mode,
            // before the smaller split pane has measured its toolbar.
            assert!(canvas.editor.start_crop());
            canvas.size = vec2(470., 420.);
            canvas.frame(Vec::new());
            assert!(canvas.editor.doc.viewport.bounds().contains([0., 0.]));
            timeout(Duration::from_secs(10), async {
                while canvas.editor.crop_dimensions().is_none() {
                    canvas.frame(Vec::new());
                    tokio::time::sleep(Duration::from_millis(4)).await;
                }
            })
            .await?;
            canvas.drain().await?;
            Ok(())
        })
        .await
}

#[tokio::test]
async fn missing_original_leaves_crop_mode_with_a_retry_hint() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasImage;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let store = CanvasStore::new(temp.path().join("drawing"));
            let mut canvas = Drawing::new(&scope, store.clone())?;
            // Copy only the scene, leaving its original in the other library.
            let other = CanvasStore::new(temp.path().join("originals"));
            let image = CanvasImage::paste(
                &other.assets(),
                &CanvasRaster::from_rgba(64, 64, vec![140; 64 * 64 * 4])?,
            )?;
            let doc = image.place(&canvas.editor.doc, [0., 0.], None)?;
            let saved = store.save_copy("Missing original".parse()?, &doc)?;
            let revision = saved.summary.revision.number;
            canvas.editor = CanvasEditor::new(saved);
            canvas.editor.act(CanvasAction::SelectAll);
            assert!(canvas.editor.start_crop());
            timeout(Duration::from_secs(10), async {
                while canvas.editor.crop.is_some() {
                    canvas.frame(Vec::new());
                    tokio::time::sleep(Duration::from_millis(4)).await;
                }
            })
            .await?;
            assert!(canvas.textures.error(image.digest()).is_some());
            let error = canvas.editor.error.take().unwrap();
            assert!(error.contains("retry"), "{error}");
            assert!(
                error.contains(canvas.textures.error(image.digest()).unwrap()),
                "{error}"
            );
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_live_crop_owns_enter_and_releasing_after_invalidation_cannot_commit() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            let original = canvas.editor.doc.clone();
            let revision = canvas.editor.summary.revision.number;
            canvas.key(Key::Enter, Modifiers::NONE);
            let reset = canvas.menu_position("Reset crop");
            let flip = canvas.menu_position("Flip horizontal");
            let hint = canvas.menu_position("Drag to reposition");
            let start = canvas.area.center() + vec2(160., 0.);
            let end = start - vec2(240., 0.);
            canvas.pointer(start, PointerButton::Primary, true);
            canvas.frame(vec![Event::PointerMoved(end)]);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                canvas.editor.crop_dimensions().as_deref(),
                Some("80 × 160 px")
            );
            assert_eq!(canvas.menu_position("Reset crop"), reset);
            assert_eq!(canvas.menu_position("Flip horizontal"), flip);
            assert_eq!(canvas.menu_position("Drag to reposition"), hint);
            canvas.editor.conflict = Some("Head changed".into());
            canvas.editor.refresh_crop(&canvas.textures);
            assert!(canvas.editor.crop.is_none() && canvas.editor.gesture.is_none());
            canvas.editor.conflict = None;
            canvas.pointer(end, PointerButton::Primary, false);
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&original));
            assert_eq!(canvas.editor.summary.revision.number, revision);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn double_click_drills_into_a_group_then_into_its_screenshot() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            let image = canvas.editor.doc.selection.clone();
            canvas.editor.actions(&[
                CanvasAction::Shape {
                    kind: CanvasElementKind::Rectangle,
                    bounds: CanvasRect::between([200., 10.], [300., 80.]),
                },
                CanvasAction::SelectAll,
                CanvasAction::Group,
            ]);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let revision = canvas.editor.summary.revision.number;
            assert_eq!(canvas.editor.doc.selection.len(), 2);
            let center = canvas.area.center();
            canvas.click(center);
            canvas.click(center);
            assert_eq!(canvas.editor.doc.selection, image);
            assert!(canvas.editor.crop.is_none());
            canvas.click(center);
            canvas.click(center);
            assert!(canvas.editor.crop.is_some());
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn compact_crop_keeps_one_row_and_both_flip_commands() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(Vec::new());
            let top = canvas.area.top();
            for width in [584., 364.] {
                canvas.size = vec2(width, 420.);
                let done = canvas.menu_position("Done");
                let reset = canvas.menu_position("Reset crop");
                let flip = canvas.menu_position("Flip");
                assert_eq!(canvas.area.top(), top, "Wrapped toolbar at width {width}");
                assert!(flip.x < width && done.x < reset.x && reset.x < flip.x);
            }
            let revision = canvas.editor.summary.revision.number;
            for (label, uv) in [
                ("Flip horizontal", [[1., 0.], [0., 1.]]),
                ("Flip vertical", [[1., 1.], [0., 0.]]),
            ] {
                let menu = canvas.menu_position("Flip");
                canvas.click(menu);
                let command = canvas.menu_position(label);
                canvas.click(command);
                canvas.drain().await?;
                assert_eq!(canvas.editor.doc.selected().unwrap().uv, uv);
                assert!(canvas.editor.crop.is_some());
                assert_eq!(canvas.area.top(), top);
            }
            assert_eq!(canvas.editor.summary.revision.number, revision + 2);
            Ok(())
        })
        .await
}

/// The production editor, including the ghosted original, crop handles,
/// texture scheduler and tessellation. Warm the chosen scale once before
/// each sweep and fail on any repeated image work inside the gesture.
#[tokio::test]
#[ignore = "Measure a live crop at four zoom levels with a full-color 4K original."]
async fn measure_4k_crop() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| run_crop_benchmark(&scope).await)
        .await
}

async fn run_crop_benchmark(scope: &CancellationScope) -> Result<()> {
    use super::super::canvas_benchmark::full_color_screenshot;
    use super::super::canvas_benchmark::percentile;
    use cloud_terrastodon_excalidraw::CanvasImage;
    use std::hint::black_box;
    use std::time::Instant;

    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let mut canvas = Drawing::new(scope, store.clone())?;
    canvas.size = vec2(1360., 840.);
    let image = CanvasImage::paste(&store.assets(), &full_color_screenshot(7)?)?;
    let drawing = image.insert_at(
        &store,
        &store.open(canvas.editor.summary.id)?,
        CanvasRect::between([-1920., -1080.], [1920., 1080.]),
    )?;
    let cropped = store.apply(
        &drawing,
        &[CanvasAction::Crop {
            bounds: CanvasRect::between([1680., 960.], [2160., 1200.]),
        }],
    )?;
    canvas.editor = CanvasEditor::new(cropped.clone());
    let primary = PointerButton::Primary;
    for zoom in [0.125, 0.25, 1., 2.] {
        let mut viewport = canvas.editor.doc.viewport;
        viewport.zoom = zoom;
        canvas.editor.view(viewport);
        assert!(canvas.editor.start_crop());
        timeout(Duration::from_secs(30), async {
            loop {
                canvas.frame(Vec::new());
                if canvas.editor.crop_dimensions().is_some() && canvas.textures.settled() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(4)).await;
            }
        })
        .await?;
        assert_eq!(
            canvas.editor.crop_dimensions().as_deref(),
            Some("480 × 240 px")
        );
        let resident = canvas.textures.resident(image.digest()).unwrap();
        let [w, h] = resident.size;
        assert_eq!(resident.original, Some([3840, 2160]));
        let counts = |textures: &CanvasTextures| {
            (
                textures.requests(),
                textures.source_decodes(),
                textures.uploads(),
            )
        };
        let before = counts(&canvas.textures);
        let start = canvas.area.center() + vec2(240. * zoom as f32, 0.);
        canvas.pointer(start, primary, true);
        let mut times = Vec::new();
        let mut smallest = f64::INFINITY;
        let mut largest = 0.0_f64;
        for frame in 0..240 {
            let offset = (frame % 60 - 30_i32) as f32 * zoom as f32 * 2.;
            let pos = start + vec2(offset, 0.);
            let clock = Instant::now();
            let output = canvas.frame(vec![Event::PointerMoved(pos)]);
            black_box(
                canvas
                    .worker
                    .ctx
                    .tessellate(output.shapes, output.pixels_per_point),
            );
            times.push(clock.elapsed().as_secs_f64() * 1000.);
            let doc = &canvas.editor.doc;
            let item = doc.selected().unwrap();
            let preview = canvas.editor.gesture.as_ref().unwrap().preview(doc, item);
            // Moving back over the starting handle restores the saved frame.
            let expected = if offset.abs() > 2. {
                480. + f64::from(offset) / zoom
            } else {
                480.
            };
            let width = preview.as_ref().unwrap_or(item).bounds.width;
            assert!(
                (width - expected).abs() < 1e-6,
                "zoom {zoom}, frame {frame}, got {width}, expected {expected}"
            );
            smallest = smallest.min(width);
            largest = largest.max(width);
            assert_eq!(
                counts(&canvas.textures),
                before,
                "Crop scheduled new image work at {zoom}"
            );
            assert_eq!(
                canvas.editor.summary.revision.number,
                cropped.summary.revision.number
            );
        }
        assert!(smallest <= 421. && largest >= 537.);
        canvas.key(Key::Escape, Modifiers::NONE);
        canvas.pointer(start, primary, false);
        canvas.key(Key::Enter, Modifiers::NONE);
        assert!(canvas.editor.crop.is_none());
        assert!(canvas.editor.doc.same_content(&cropped.document));
        println!(
            "crop_4k zoom={zoom} size={w}x{h} frames={} resident_mib={:.3} \
             requests=0 decodes=0 uploads=0 p50_ms={:.3} p95_ms={:.3} max_ms={:.3}",
            times.len(),
            canvas.textures.bytes() as f64 / 1048576.,
            percentile(&mut times, 50),
            percentile(&mut times, 95),
            percentile(&mut times, 100)
        );
    }
    canvas.drain().await?;
    Ok(())
}

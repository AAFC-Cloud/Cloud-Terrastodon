use super::*;

fn click_with(canvas: &mut Drawing, pos: Pos2, modifiers: Modifiers) {
    for pressed in [true, false] {
        canvas.pointer_with(pos, PointerButton::Primary, pressed, modifiers);
    }
}

#[tokio::test]
async fn group_shortcuts_menus_and_member_selection_share_the_same_undo_chain() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            // These gestures use the right side of the canvas under the floating Style panel.
            canvas.editor.style_hidden = true;
            canvas.size = vec2(640., 520.);
            canvas.frame(Vec::new());
            let left = pos2(140., 185.);
            let right = pos2(365., 185.);
            for center in [left, right] {
                canvas.key(Key::R, Modifiers::NONE);
                let half = vec2(55., 39.);
                canvas.drag(center - half, center + half, PointerButton::Primary);
            }
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.key(Key::G, Modifiers::COMMAND);
            canvas.drain().await?;
            let group = canvas.editor.summary.clone();
            assert_eq!(group.revision.change, "Group");
            assert_eq!(group.selection.len(), 2);
            assert!(canvas.editor.doc.grouping().can_ungroup());

            let blank = pos2(540., 378.);
            canvas.click(blank);
            assert!(canvas.editor.doc.selection.is_empty());
            canvas.click(left);
            assert_eq!(canvas.editor.doc.selection.len(), 2);
            click_with(&mut canvas, right, Modifiers::SHIFT);
            assert!(canvas.editor.doc.selection.is_empty());
            let start = left - vec2(78., 56.);
            canvas.drag(start, left + vec2(73., 50.), PointerButton::Primary);
            assert_eq!(canvas.editor.doc.selection.len(), 2);
            click_with(&mut canvas, right, Modifiers::COMMAND);
            assert_eq!(canvas.editor.doc.selection, group.selection[1..]);
            assert!(!canvas.editor.doc.grouping().can_ungroup());
            canvas.key(Key::G, Modifiers::COMMAND | Modifiers::SHIFT);
            assert_eq!(canvas.editor.doc.selection.len(), 1);

            // Alt is for copying on drag. It cannot start, finish or
            // combine with a normal click to activate a member or its text.
            for (first, second) in [
                (Modifiers::ALT, Modifiers::ALT),
                (Modifiers::ALT, Modifiers::NONE),
                (Modifiers::NONE, Modifiers::ALT),
            ] {
                canvas.click(blank);
                click_with(&mut canvas, left, first);
                click_with(&mut canvas, left, second);
                assert!(canvas.editor.dialog.is_none());
                assert_eq!(canvas.editor.doc.selection, group.selection);
            }

            // The first and second group clicks are too far apart to be a
            // double-click, even with a quick preceding click on blank space.
            canvas.click(blank);
            canvas.click(left);
            canvas.time += 0.21;
            canvas.click(left);
            assert_eq!(canvas.editor.doc.selection.len(), 2);
            for gap in [0., 0.7] {
                canvas.click(blank);
                canvas.time += gap;
                canvas.click(left);
                assert_eq!(canvas.editor.doc.selection, group.selection);
                canvas.click(left);
                assert_eq!(canvas.editor.doc.selection, group.selection[..1]);
                assert!(canvas.editor.dialog.is_none());
            }
            canvas.click(blank);
            let old = canvas
                .editor
                .doc
                .drawing()
                .elements
                .iter()
                .map(|item| item.bounds)
                .collect::<Vec<_>>();
            canvas.drag(right, right + vec2(16., 28.), PointerButton::Primary);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selection.len(), 2);
            assert_eq!(
                canvas.editor.summary.revision.number,
                group.revision.number + 1
            );
            for (item, original) in canvas.editor.doc.drawing().elements.iter().zip(old) {
                assert_eq!(item.bounds, original.translated([16., 28.]));
            }
            canvas.key(Key::G, Modifiers::COMMAND | Modifiers::SHIFT);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.change, "Ungroup");
            assert!(canvas.editor.doc.grouping().can_group());

            for name in ["Group", "Ungroup"] {
                let more = canvas.menu_position("More");
                canvas.click(more);
                let button = canvas.menu_position(name);
                canvas.click(button);
                canvas.drain().await?;
                assert_eq!(canvas.editor.summary.revision.change, name);
            }
            canvas.frame(Vec::new());
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.grouping().can_ungroup());
            canvas.key(Key::Y, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.grouping().can_group());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn marquee_ignores_an_unlocked_label_on_a_locked_owner() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let store = CanvasStore::new(temp.path().to_owned());
            let mut canvas = Drawing::new(&scope, store.clone())?;
            canvas.frame(Vec::new());
            for center in [pos2(210., 285.), pos2(490., 285.)] {
                canvas.key(Key::R, Modifiers::NONE);
                let half = vec2(80., 48.);
                canvas.drag(center - half, center + half, PointerButton::Primary);
            }
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.key(Key::G, Modifiers::COMMAND);
            canvas.drain().await?;
            let doc = &canvas.editor.doc;
            let both = doc.selection.clone();
            let labeled = doc.apply(&[
                CanvasAction::Select {
                    ids: both[..1].to_vec(),
                },
                CanvasAction::Label {
                    text: "Locked".into(),
                },
            ])?;
            let membership = facet_json::to_string(&labeled.drawing().elements[0].group_ids)?;
            let source = labeled.scene().excalidraw_json(&store.assets())?;
            // Corrupt only the first rectangle. Its bound label is still valid.
            let broken = source.replacen(
                &format!(r#""groupIds":{membership}"#),
                r#""groupIds":42"#,
                1,
            );
            let scene = CanvasScene::import_excalidraw(&broken, &store.assets())?;
            let base = store.create("Imported diagram".parse()?, None, scene)?;
            assert!(base.document.drawing().elements[0].locked);
            assert!(!base.document.drawing().elements[1].locked);
            let mut doc = base.document.clone();
            doc.viewport = labeled.viewport;
            canvas.editor = CanvasEditor::new(store.save_editor_view(&base, doc)?);
            canvas.frame(Vec::new());
            canvas.drag(pos2(90., 150.), pos2(660., 425.), PointerButton::Primary);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selection, both[1..]);
            assert_eq!(canvas.editor.summary.revision.number, 0);
            assert_eq!(canvas.editor.doc.scene(), base.document.scene());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_locked_arrow_stays_in_place_through_a_drag_and_rejected_release() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let store = CanvasStore::new(temp.path().to_owned());
            let mut canvas = Drawing::new(&scope, store.clone())?;
            let primary = PointerButton::Primary;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(130., 250.), pos2(290., 350.), primary);
            canvas.key(Key::A, Modifiers::NONE);
            canvas.drag(pos2(286., 299.), pos2(641., 300.), primary);
            canvas.drain().await?;
            let doc = &canvas.editor.doc;
            assert!(doc.drawing().elements[1].bindings[0].is_some());
            let source = doc.scene().excalidraw_json(&store.assets())?;
            let (shapes, tail) = source.rsplit_once(r#""locked":false"#).unwrap();
            let input = format!(r#"{shapes}"locked":true{tail}"#);
            let scene = CanvasScene::import_excalidraw(&input, &store.assets())?;
            let base = store.create("Connected".parse()?, None, scene)?;
            let mut view = base.document.clone();
            view.viewport = doc.viewport;
            canvas.editor = CanvasEditor::new(store.save_editor_view(&base, view)?);
            canvas.frame(Vec::new());
            let origin = pos2(180., 280.);
            let target = origin + vec2(25., 40.);
            canvas.pointer(origin, primary, true);
            canvas.frame(vec![Event::PointerMoved(target)]);
            let doc = &canvas.editor.doc;
            let gesture = canvas.editor.gesture.as_ref().unwrap();
            let arrow = &doc.drawing().elements[1];
            let id = arrow.id.clone();
            assert!(arrow.locked);
            assert!(gesture.preview(doc, arrow).is_none());
            canvas.pointer(target, primary, false);
            let message = canvas.editor.error.take().unwrap();
            assert!(
                message.contains("locked") && message.contains(&id.0),
                "{message}"
            );
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.scene(), base.document.scene());
            let reopened = store.open(base.summary.id)?;
            assert_eq!(reopened.summary.revision, base.summary.revision);
            assert_eq!(reopened.document.scene(), base.document.scene());
            Ok(())
        })
        .await
}

/// Repeat one 4K image to isolate group dragging from cold image I/O.
/// Use the real editor, including pointer routing and egui tessellation.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Measures CPU frame percentiles for dense 4K image selections."]
async fn dragging_selected_4k_copies() -> Result<()> {
    use crate::canvas::canvas_benchmark::screenshot;
    use crate::canvas::canvas_gesture::CanvasGesture;
    use cloud_terrastodon_excalidraw::CanvasImage;
    use std::hint::black_box;
    use std::time::Instant;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let store = CanvasStore::new(dir.path().to_owned());
            let image = CanvasImage::paste(&store.assets(), &screenshot(0)?)?;
            for columns in [4, 8, 16, 32] {
                let mut canvas = Drawing::new(&scope, store.clone())?;
                let base = store.open(canvas.editor.summary.id)?;
                let mut doc = base.document.clone();
                let count = columns * columns;
                for i in 0..count {
                    let at = [f64::from(i % columns) * 3936., f64::from(i / columns) * 2256.];
                    doc = image.place(&doc, at, Some(3840.0.try_into()?))?;
                }
                doc = doc.apply(&[CanvasAction::SelectAll, CanvasAction::Group, CanvasAction::Fit { selection: false, zoom_in: false }])?;
                canvas.editor = CanvasEditor::new(store.commit(&base, doc, "Image selection")?);
                timeout(Duration::from_secs(30), async {
                    loop {
                        canvas.frame(Vec::new());
                        if canvas.textures.settled() && canvas.textures.uploads() > 0 {
                            break;
                        }
                        tokio::task::yield_now().await;
                    }
                }).await?;
                for _ in 0..4 {
                    canvas.frame(Vec::new());
                }
                let reads = canvas.textures.requests();
                let uploads = canvas.textures.uploads();
                let doc = &canvas.editor.doc;
                let [x, y] = doc.viewport.screen(doc.drawing().elements[0].bounds.center());
                let start = canvas.area.min + vec2(x as f32, y as f32);
                canvas.pointer(start, PointerButton::Primary, true);
                assert!(matches!(canvas.editor.gesture, Some(CanvasGesture::Move { .. })));
                assert_eq!(canvas.editor.doc.selection.len(), count as usize);
                let mut samples = Vec::new();
                for i in 0..100 {
                    let pos = start + vec2(12. + (i % 20) as f32, 8. + (i % 5) as f32);
                    let clock = Instant::now();
                    let output = canvas.frame(vec![Event::PointerMoved(pos)]);
                    black_box(canvas.worker.ctx.tessellate(output.shapes, output.pixels_per_point));
                    samples.push(clock.elapsed().as_secs_f64() * 1000.);
                }
                assert_eq!(canvas.textures.requests(), reads);
                assert_eq!(canvas.textures.uploads(), uploads);
                canvas.key(Key::Escape, Modifiers::NONE);
                canvas.pointer(start, PointerButton::Primary, false);
                canvas.drain().await?;
                assert_eq!(canvas.editor.summary.revision.number, 1);
                samples.sort_by(f64::total_cmp);
                println!("CTCANVAS group_drag={count} frames=100 p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3} reads=0 uploads=0", samples[49], samples[94], samples[98], samples[99]);
                measure_group_release(&mut canvas, count as usize).await?;
            }
            Ok(())
        })
        .await
}

/// Time a real pointer release and then wait separately for the backing
/// revision. Reopen the saved drawing before checking undo and redo.
async fn measure_group_release(canvas: &mut Drawing, count: usize) -> Result<()> {
    use crate::canvas::canvas_gesture::CanvasGesture;
    use std::hint::black_box;
    use std::time::Instant;
    let reads = canvas.textures.requests();
    let uploads = canvas.textures.uploads();
    let mut releases = Vec::new();
    let mut saves = Vec::new();
    for i in 0..9 {
        // Keep separate drags outside the platform double-click interval.
        canvas.time += 1.;
        let doc = &canvas.editor.doc;
        let old_x = doc.drawing().elements[0].bounds.x;
        let [x, y] = doc
            .viewport
            .screen(doc.drawing().elements[0].bounds.center());
        let from = canvas.area.min + vec2(x as f32, y as f32);
        let sign = if i % 2 == 0 { 1. } else { -1. };
        let to = from + vec2(9., 5.) * sign;
        canvas.pointer(from, PointerButton::Primary, true);
        canvas.frame(vec![Event::PointerMoved(to)]);
        assert!(matches!(
            canvas.editor.gesture,
            Some(CanvasGesture::Move { .. })
        ));
        let clock = Instant::now();
        let output = canvas.frame(vec![Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        black_box(
            canvas
                .worker
                .ctx
                .tessellate(output.shapes, output.pixels_per_point),
        );
        releases.push(clock.elapsed().as_secs_f64() * 1000.);
        canvas.drain().await?;
        saves.push(clock.elapsed().as_secs_f64() * 1000.);
        assert_eq!(canvas.editor.summary.revision.number, i + 2);
        assert_eq!(canvas.editor.doc.selection.len(), count);
        assert!((canvas.editor.doc.drawing().elements[0].bounds.x - old_x) * f64::from(sign) > 0.);
    }
    assert_eq!(canvas.textures.requests(), reads);
    assert_eq!(canvas.textures.uploads(), uploads);
    let reopened = canvas.worker.store.open(canvas.editor.summary.id)?;
    assert_eq!(reopened.document.drawing(), canvas.editor.doc.drawing());
    let prior = canvas
        .worker
        .store
        .open_at(reopened.summary.id, reopened.summary.revision.undo)?;
    canvas.editor = CanvasEditor::new(reopened.clone());
    canvas.frame(Vec::new());
    canvas.key(Key::Z, Modifiers::COMMAND);
    canvas.drain().await?;
    assert_eq!(
        canvas.editor.summary.revision.scene,
        prior.summary.revision.scene
    );
    assert_eq!(canvas.editor.doc.drawing(), prior.document.drawing());
    canvas.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    canvas.drain().await?;
    assert_eq!(
        canvas.editor.summary.revision.scene,
        reopened.summary.revision.scene
    );
    assert_eq!(canvas.editor.doc.drawing(), reopened.document.drawing());
    releases.sort_by(f64::total_cmp);
    saves.sort_by(f64::total_cmp);
    println!(
        "CTCANVAS group_release={count} frames=9 p50_ms={:.3} max_ms={:.3} \
    through_save_p50_ms={:.3} through_save_max_ms={:.3} reads=0 uploads=0",
        releases[4], releases[8], saves[4], saves[8]
    );
    Ok(())
}

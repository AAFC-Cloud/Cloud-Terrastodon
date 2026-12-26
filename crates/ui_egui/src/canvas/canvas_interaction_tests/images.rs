use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn independent_image_preparation_preserves_paste_order_and_the_original_view() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasHistoryAction;
    use cloud_terrastodon_excalidraw::CanvasImage;
    use cloud_terrastodon_excalidraw::CanvasRaster;
    use std::sync::mpsc;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let original = canvas.editor.doc.viewport;
            let at = [[-100., -30.], [100., 20.]];
            let (release, wait) = mpsc::sync_channel(1);
            let colors = [[70, 129, 238, 255], [188, 85, 56, 255]];
            canvas.editor.paste_from(&canvas.worker, at[0], move || {
                wait.recv_timeout(Duration::from_secs(12))?;
                CanvasRaster::from_rgba(1280, 720, colors[0].repeat(1280 * 720))
            });
            let (capture, ready) = mpsc::sync_channel(1);
            canvas.editor.paste_from(&canvas.worker, at[1], move || {
                ready.recv_timeout(Duration::from_secs(12))?;
                CanvasRaster::from_rgba(1280, 720, colors[1].repeat(1280 * 720))
            });
            canvas.editor.finish(&canvas.worker);
            canvas.editor.zoom(1. / 32., None);
            canvas.frame(Vec::new());
            capture.send(())?;
            // The first capture is held back. The second can already be drawn
            // while the writer waits to commit in gesture order.
            timeout(Duration::from_secs(10), async {
                loop {
                    canvas.frame(vec![]);
                    if let Some([width, height]) =
                        canvas.editor.pastes.get(1).and_then(|p| p.preview_size())
                    {
                        assert!(
                            width <= 32 && height <= 18,
                            "Oversized preview {width} × {height}"
                        );
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(4)).await;
                }
            })
            .await?;
            assert!(canvas.editor.doc.drawing().elements.is_empty());
            canvas.editor.zoom(64., None);
            assert_eq!(canvas.editor.doc.viewport.zoom, 2.);
            release.send(())?;
            canvas.drain().await?;
            assert!(canvas.editor.pastes.is_empty());
            assert_eq!(canvas.editor.doc.viewport.zoom, 2.);
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 2);
            assert_eq!(canvas.editor.summary.revision.number, 2);
            for (index, item) in canvas.editor.doc.drawing().elements.iter().enumerate() {
                let expected = CanvasImage::placement([1280, 720], original, at[index], None)?;
                assert_eq!(item.bounds, expected);
                let digest = canvas
                    .editor
                    .doc
                    .scene()
                    .asset(item.file_id.as_ref().unwrap())
                    .unwrap()
                    .digest()
                    .unwrap();
                let bytes = canvas.worker.store.assets().read(digest)?;
                let (pixels, _) = CanvasRaster::decode(&bytes)?;
                assert_eq!(&pixels.bytes()[..4], &colors[index]);
                if index == 1 {
                    assert!(canvas.textures.get(digest).is_some());
                }
            }
            canvas.editor.history_action(CanvasHistoryAction::Undo);
            canvas.editor.finish(&canvas.worker);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 1);
            assert_eq!(
                canvas.editor.doc.drawing().elements[0].bounds.center(),
                at[0]
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn copy_as_png_flushes_selection_without_a_revision_or_desktop_write() -> Result<()> {
    use crate::canvas::canvas_change::CanvasChange;
    use std::sync::mpsc;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.act(CanvasAction::Text {
                at: [-500., 0.],
                text: "Other".into(),
            });
            canvas.editor.act(CanvasAction::Text {
                at: [270., 0.],
                text: "Copy".into(),
            });
            let selected = canvas.editor.doc.selection.clone();
            let mut widths = Vec::new();
            for ids in [Vec::new(), selected.clone()] {
                canvas.editor.act(CanvasAction::Select { ids: ids.clone() });
                let (tx, rx) = mpsc::sync_channel(1);
                canvas
                    .editor
                    .special(CanvasChange::CopyImage(Box::new(move |pixels| {
                        tx.send(pixels.size())
                            .map_err(|_| eyre::eyre!("Missing recipient"))
                    })));
                canvas.editor.finish(&canvas.worker);
                canvas.drain().await?;
                widths.push(rx.try_recv()?[0]);
                assert_eq!(canvas.editor.summary.revision.number, 2);
                assert_eq!(canvas.editor.doc.selection, ids);
                assert_eq!(canvas.editor.summary.selection, ids);
            }
            assert!(widths[0] > 770 && widths[1] < 200, "{widths:?}");

            // Validate before even checking the system clipboard sequence.
            assert!(!canvas.editor.doc.selection.is_empty());
            canvas.editor.path.push([14., 19.]);
            assert!(!canvas.editor.ready_to_copy());
            assert!(
                canvas
                    .editor
                    .error
                    .take()
                    .is_some_and(|e| e.contains("Press Enter"))
            );
            // Exercise the real action entry points as well as the predicate.
            // With an unfinished path nothing may reach the worker or writer.
            let rejected = |editor: &mut CanvasEditor| {
                assert!(!editor.pending_save());
                assert!(editor.pastes.is_empty());
                assert_eq!(editor.doc.selection, selected);
                assert!(
                    editor
                        .error
                        .take()
                        .is_some_and(|e| e.contains("Press Enter"))
                );
            };
            for event in [Event::Copy, Event::Cut] {
                canvas.clipboard_frame(vec![event], |_, _, _| panic!("Unexpected paste"));
                rejected(&mut canvas.editor);
            }
            canvas.editor.copy_image();
            rejected(&mut canvas.editor);
            canvas.editor.paste(&canvas.worker, [0., 0.]);
            rejected(&mut canvas.editor);
            canvas.editor.paste_shortcut(&canvas.worker, [0., 0.]);
            rejected(&mut canvas.editor);
            canvas.editor.image_files(
                &canvas.worker,
                canvas.editor.doc.viewport,
                [0., 0.],
                vec![temp.path().join("a.png"), temp.path().join("b.png")],
            );
            rejected(&mut canvas.editor);
            canvas.editor.path.clear();

            // Run the focused editor input hook without submitting any
            // operating-system transfer. No selection means copy all.
            canvas.click(pos2(460., 370.));
            canvas.drain().await?;
            assert!(canvas.editor.doc.selection.is_empty());
            let key = |modifiers, pressed| Event::Key {
                key: Key::C,
                pressed,
                repeat: false,
                modifiers,
                physical_key: Some(Key::C),
            };
            let copy = Modifiers::ALT | Modifiers::SHIFT;
            for modifiers in [
                Modifiers::ALT,
                Modifiers::SHIFT,
                Modifiers::COMMAND | Modifiers::ALT,
            ] {
                canvas.clipboard_frame(
                    vec![key(modifiers, true), key(modifiers, false)],
                    |_, _, _| panic!("Unexpected paste"),
                );
                assert!(!canvas.editor.busy);
            }
            canvas.editor.path.push([14., 19.]);
            canvas.clipboard_frame(vec![key(copy, true), key(copy, false)], |_, _, _| {
                panic!("Unexpected paste")
            });
            assert!(
                !canvas.editor.busy,
                "An unfinished path cannot be copied as pixels"
            );
            assert!(
                canvas
                    .editor
                    .error
                    .take()
                    .is_some_and(|message| message.contains("Press Enter"))
            );
            canvas.editor.path.clear();
            // egui marks subsequent presses as repeats until C is released.
            canvas.clipboard_frame(
                vec![key(Modifiers::ALT, true), key(copy, true), key(copy, false)],
                |_, _, _| panic!("Unexpected paste"),
            );
            assert!(!canvas.editor.busy);
            canvas.clipboard_frame(vec![key(copy, true), key(copy, false)], |_, _, _| {
                panic!("Unexpected paste")
            });
            assert!(canvas.editor.busy);
            assert!(!canvas.editor.saving);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn portable_paste_and_failed_cut_use_the_editor_queue_without_os_clipboard_access()
-> Result<()> {
    use crate::canvas::canvas_change::CanvasChange;
    use cloud_terrastodon_excalidraw::CanvasClipboard;
    use std::sync::mpsc;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(120., 250.), pos2(320., 350.), PointerButton::Primary);
            canvas.editor.act(CanvasAction::Label {
                text: "Release".into(),
            });
            let source = canvas.editor.doc.clone();
            let (tx, rx) = mpsc::sync_channel(1);
            canvas.editor.special(CanvasChange::CopySelection {
                cut: false,
                deliver: Box::new(move |text| {
                    tx.send(text)
                        .map_err(|_| eyre::eyre!("Closed test clipboard"))
                }),
            });
            canvas.frame(vec![]);
            canvas.drain().await?;
            let text = rx.try_recv()?;
            let roundtrip = CanvasClipboard::read(&text, &canvas.worker.store.assets())?.unwrap();
            assert_eq!(roundtrip.to_text(&canvas.worker.store.assets())?, text);
            assert_eq!(canvas.editor.summary.revision.number, 2);
            let at = pos2(650., 370.);
            canvas.frame(vec![Event::PointerMoved(at), Event::Paste(text)]);
            assert!(canvas.editor.busy);
            assert!(canvas.editor.pastes.is_empty());
            canvas.drain().await?;
            let doc = &canvas.editor.doc;
            assert_eq!(doc.drawing().elements.len(), 4);
            let owner = doc.selected().unwrap();
            assert_ne!(owner.id, source.selected().unwrap().id);
            let expected = doc.viewport.world([
                f64::from(at.x - canvas.area.min.x),
                f64::from(at.y - canvas.area.min.y),
            ]);
            assert_eq!(owner.bounds.center(), expected);
            assert_eq!(
                doc.drawing().label_for(&owner.id).unwrap().text.as_deref(),
                Some("Release")
            );
            canvas.editor.special(CanvasChange::CopySelection {
                cut: true,
                deliver: Box::new(|_| Err(eyre::eyre!("Simulated clipboard failure"))),
            });
            canvas.frame(vec![]);
            timeout(Duration::from_secs(12), async {
                while canvas.editor.saving {
                    canvas.editor.poll(&mut canvas.textures);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(
                canvas
                    .editor
                    .error
                    .take()
                    .unwrap()
                    .contains("Simulated clipboard failure")
            );
            let reopened = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(reopened.summary.revision.number, 3);
            assert_eq!(reopened.document.drawing().elements.len(), 4);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing(), source.drawing());
            canvas.frame(vec![Event::Paste("{\"state\":\"pending\"}".into())]);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.selected().unwrap().text.as_deref(),
                Some("{\"state\":\"pending\"}")
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

/// Menu and Shift+Insert text pastes have no matching V release. The
/// next image-only release must still reach the focused drawing once.
#[tokio::test]
async fn a_menu_text_paste_does_not_eat_the_next_screenshot() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasRaster;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            drawing.frame_with(vec![Event::Paste("A note".into())], Modifiers::SHIFT);
            drawing.frame(Vec::new());
            let mut captures = 0;
            drawing.clipboard_frame(
                vec![Event::Key {
                    key: Key::V,
                    physical_key: Some(Key::V),
                    pressed: false,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                |editor, worker, at| {
                    captures += 1;
                    editor.paste_from(worker, at, || {
                        CanvasRaster::from_rgba(16, 4, vec![190; 256])
                    });
                },
            );
            assert_eq!(captures, 1);
            drawing.editor.finish(&drawing.worker);
            drawing.drain().await?;
            let elements = &drawing.editor.doc.drawing().elements;
            assert_eq!(elements.len(), 2);
            assert_eq!(elements[0].text.as_deref(), Some("A note"));
            assert_eq!(elements[1].kind, CanvasElementKind::Image);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn first_paint_counts_visible_placements_then_returns_to_the_normal_hint() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasImage;
    use cloud_terrastodon_excalidraw::CanvasRaster;
    use eframe::egui::Shape;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let store = CanvasStore::new(dir.path().to_owned());
            let mut drawing = Drawing::new(&scope, store.clone())?;
            let image = |color: [u8; 4]| {
                CanvasImage::paste(
                    &store.assets(),
                    &CanvasRaster::from_rgba(64, 36, color.repeat(64 * 36))?,
                )
            };
            let warm = image([116, 202, 98, 255])?;
            let cold = image([206, 52, 41, 255])?;
            let hidden = image([31, 96, 234, 255])?;
            let doc = warm.place(&drawing.editor.doc, [-100., 0.], None)?;
            drawing.editor = CanvasEditor::new(store.save_copy("Warm".parse()?, &doc)?);
            timeout(Duration::from_secs(5), async {
                while drawing.textures.get(warm.digest()).is_none() {
                    drawing.frame(vec![]);
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }).await?;
            let doc = warm.place(&doc, [0., 0.], None)?;
            let doc = cold.place(&doc, [100., 0.], None)?;
            let doc = hidden.place(&doc, [2000., 0.], None)?;
            drawing.editor = CanvasEditor::new(store.save_copy("Four placements".parse()?, &doc)?);
            let shows_progress = |drawing: &mut Drawing| {
                drawing.frame(vec![]).shapes.iter().any(|paint| {
                    matches!(&paint.shape, Shape::Text(text) if text.galley.text() == "2 of 3 images shown")
                })
            };
            assert!(shows_progress(&mut drawing));
            timeout(Duration::from_secs(5), async {
                while drawing.textures.get(cold.digest()).is_none() {
                    drawing.frame(vec![]);
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }).await?;
            assert!(!shows_progress(&mut drawing));
            assert!(drawing.textures.get(hidden.digest()).is_none());
            assert_eq!(drawing.textures.requests(), 2);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_failed_original_keeps_its_preview_and_waits_for_an_explicit_retry() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasImage;
    use cloud_terrastodon_excalidraw::CanvasRaster;
    use eframe::egui::Shape;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let store = CanvasStore::new(dir.path().to_owned());
            let assets = store.assets();
            let mut drawing = Drawing::new(&scope, store.clone())?;
            drawing.editor.flush_view(&drawing.worker);
            drawing.drain().await?;
            let pixels = CanvasRaster::from_rgba(1280, 720, [42, 81, 90, 255].repeat(1280 * 720))?;
            let image = CanvasImage::paste(&assets, &pixels)?;
            let key = image.digest();
            let original = assets.read(key)?;
            let path = assets.directory.join(key.to_string());
            std::fs::write(&path, b"synthetic damage")?;
            let doc = image.place(&drawing.editor.doc, [0., 0.], Some(1280.0.try_into()?))?;
            let snapshot = store.save_copy("Detail failure".parse()?, &doc)?;
            drawing.editor = CanvasEditor::new(snapshot);
            let labels = |drawing: &mut Drawing| {
                drawing
                    .frame(vec![])
                    .shapes
                    .into_iter()
                    .filter_map(|clipped| {
                        if let Shape::Text(text) = clipped.shape {
                            let pos = text.pos + vec2(3., 3.);
                            if clipped.clip_rect.contains(pos) {
                                return Some((text.galley.text().to_owned(), pos));
                            }
                        }
                        None
                    })
                    .collect::<Vec<_>>()
            };
            timeout(Duration::from_secs(8), async {
                while drawing.textures.error(key).is_none() {
                    drawing.frame(vec![]);
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            })
            .await?;
            assert!(
                drawing
                    .textures
                    .error(key)
                    .unwrap()
                    .contains("integrity verification")
            );
            let preview = drawing.textures.get(key).unwrap();
            let requests = drawing.textures.requests();
            for _ in 0..40 {
                drawing.frame(vec![]);
                assert_eq!(drawing.textures.requests(), requests);
                assert_eq!(drawing.textures.get(key), Some(preview));
            }
            let find = |values: &[(String, Pos2)], name: &str| {
                values
                    .iter()
                    .find(|(label, _)| label.contains(name))
                    .map(|(_, pos)| *pos)
            };
            assert!(find(&labels(&mut drawing), "1 image issue").is_some());
            let saved_view = drawing.editor.doc.viewport;
            drawing.size = vec2(360., 475.);
            drawing.editor.conflict = Some("Concurrent edit".into());
            drawing.frame(vec![]);
            let menu = find(&labels(&mut drawing), "1 image issue").unwrap();
            drawing.click(menu);
            let visible = labels(&mut drawing);
            assert!(find(&visible, "Preview only").is_some(), "{visible:?}");
            assert!(find(&visible, "integrity verification").is_some());
            let retry = find(&visible, "Retry visible images").unwrap();
            std::fs::write(&path, original)?;
            drawing.click(retry);
            timeout(Duration::from_secs(8), async {
                while drawing.textures.get(key) == Some(preview) {
                    drawing.frame(vec![]);
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            })
            .await?;
            assert!(drawing.textures.get(key).is_some());
            assert_eq!(drawing.textures.requests(), requests + 1);
            assert!(drawing.textures.error(key).is_none());
            assert!(find(&labels(&mut drawing), "image issue").is_none());
            assert_eq!(drawing.editor.doc.viewport, saved_view);
            assert!(!drawing.editor.pending_save());
            assert_eq!(
                drawing.editor.conflict.take().as_deref(),
                Some("Concurrent edit")
            );
            drawing.drain().await?;
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

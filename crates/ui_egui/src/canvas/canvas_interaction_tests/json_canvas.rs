use super::*;
use crate::canvas::canvas_dialog::CanvasDialog;
use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::JsonCanvas;
use std::path::Path;

#[tokio::test]
async fn companion_import_is_a_distinct_opt_in_from_overview_and_discovery() -> Result<()> {
    use crate::canvas::canvas_library::CanvasLibrary;
    use cloud_terrastodon_excalidraw::CanvasImage;
    use cloud_terrastodon_excalidraw::CanvasRaster;
    use eframe::egui::Shape;
    use std::fs;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let root = dir.path().join("out");
            fs::create_dir(&root)?;
            let store = CanvasStore::new(dir.path().join("source"));
            let doc = store.create("Photo".parse()?, None, CanvasScene::blank()?)?;
            let pixels = CanvasRaster::from_rgba(8, 4, [0, 60, 160, 255].repeat(32))?;
            let source = CanvasImage::paste(&store.assets(), &pixels)?;
            let image = source.insert(
                &store,
                &doc,
                Some(10.0.try_into()?),
                Some(0.0.try_into()?),
                Some(80.0.try_into()?),
            )?;
            let path = root.join("photo.canvas");
            store.export(
                &image,
                &path,
                CanvasExportOptions {
                    allow_lossy: true,
                    ..Default::default()
                },
                &scope,
            )?;
            let target = CanvasStore::new(dir.path().join("destination"));
            let mut library = CanvasLibrary::new(target.clone());
            library.folders = target.configure_folder(&root, true)?;
            library.discovery = Some(target.discover(&scope)?);
            assert_eq!(library.discovery.as_ref().unwrap().files.len(), 1);
            assert!(!target.assets().directory.exists());
            for (folder, with_images, width) in [
                (false, false, 460.),
                (false, true, 920.),
                (true, true, 460.),
            ] {
                let worker = CanvasWorker {
                    ctx: Context::default(),
                    store: target.clone(),
                    tracker: AppWorkTracker::new(),
                    scope: scope.clone(),
                };
                library.import_path = path.display().to_string();
                let mut draw = |events| {
                    let mut output = worker.ctx.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 630.))),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            if folder {
                                library.folders_ui(ui, &worker);
                            } else {
                                library.overview(ui, &worker, true);
                            }
                        },
                    );
                    output.textures_delta.clear();
                    let mut button = None;
                    for paint in output.shapes {
                        if let Shape::Text(text) = paint.shape {
                            let label = text.galley.text();
                            let want = if with_images {
                                "Import with images"
                            } else {
                                "Import"
                            };
                            assert!(!label.contains("use of widget ID"), "{label}");
                            if label == want {
                                let pos = text.pos + text.galley.size() / 2.;
                                assert!(
                                    pos.x < width && paint.clip_rect.contains(pos),
                                    "{folder} {pos:?}"
                                );
                                button = Some(pos);
                            }
                        }
                    }
                    button
                };
                draw(vec![]);
                let pos = draw(vec![]).unwrap();
                for pressed in [true, false] {
                    draw(vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            pressed,
                            button: PointerButton::Primary,
                            modifiers: Modifiers::NONE,
                        },
                    ]);
                }
                assert!(
                    library.job.is_some(),
                    "No import request for {folder} {with_images}"
                );
                let opened = timeout(Duration::from_secs(8), async {
                    loop {
                        if let Some(id) = library.receive(&worker) {
                            break id;
                        }
                        assert!(library.error.is_none(), "{:?}", library.error);
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                let fresh = target.open(opened)?;
                let item = &fresh.document.drawing().elements[0];
                if with_images {
                    assert_eq!(item.kind, CanvasElementKind::Image);
                    let asset = fresh
                        .document
                        .scene()
                        .asset(item.file_id.as_ref().unwrap())
                        .unwrap();
                    assert_eq!(asset.digest(), Some(source.digest()));
                } else {
                    assert!(item.reference.as_deref().is_some());
                    assert!(!target.assets().directory.exists());
                }
                worker.tracker.finish(&scope).await?;
            }
            Ok(())
        })
        .await
}

fn world(canvas: &Drawing, point: [f64; 2]) -> Pos2 {
    let [x, y] = canvas.editor.doc.viewport.screen(point);
    canvas.area.min + vec2(x as f32, y as f32)
}

#[tokio::test]
async fn fractional_zoom_moves_and_resizes_json_nodes_without_rounding_on_export() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../excalidraw/tests/fixtures/jsoncanvas/sample.canvas");
            let sample: JsonCanvas = facet_json::from_str(&std::fs::read_to_string(&path)?)?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let snapshot = canvas.worker.store.import(&path)?;
            let id = snapshot.summary.id;
            canvas.editor = CanvasEditor::new(snapshot);
            canvas.frame(vec![]);
            canvas.key(Key::Num1, Modifiers::SHIFT);
            canvas.frame(vec![]);
            // Captions and text cards are independent of Excalidraw
            // bound labels, whose minimum font metrics can be fractional.
            for node in &sample.nodes {
                let doc = &canvas.editor.doc;
                let card = doc.drawing().element(&node.id).unwrap();
                assert!(!card.can_label());
                assert!(
                    doc.apply(&[
                        CanvasAction::Select {
                            ids: vec![node.id.clone()]
                        },
                        CanvasAction::Label {
                            text: "Separate label".into()
                        },
                    ])
                    .is_err()
                );
            }
            let node = &sample.nodes[2];
            let edge = &sample.edges[0];
            assert!(canvas.editor.doc.viewport.zoom < 1.);
            let b = canvas
                .editor
                .doc
                .drawing()
                .element(&node.id)
                .unwrap()
                .bounds;
            let [x, y] = b.center();
            let from = world(&canvas, [x, y]);
            let to = world(&canvas, [x + 15.36, y + 8.9]);
            canvas.drag(from, to, PointerButton::Primary);
            let moved = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!(moved, b.translated([15., 9.]));
            let [x, y] = moved.end();
            let from = world(&canvas, [x, y]);
            let to = world(&canvas, [x + 12.38, y + 10.19]);
            canvas.pointer(from, PointerButton::Primary, true);
            canvas.frame(vec![Event::PointerMoved(to)]);
            let doc = &canvas.editor.doc;
            let preview = canvas
                .editor
                .gesture
                .as_ref()
                .unwrap()
                .preview(doc, doc.drawing().element(&node.id).unwrap())
                .unwrap();
            assert_eq!(preview.bounds.width, b.width + 12.);
            assert_eq!(preview.bounds.height, b.height + 10.);
            canvas.pointer(to, PointerButton::Primary, false);
            let doc = &canvas.editor.doc;
            assert_eq!(doc.selected().unwrap().bounds, preview.bounds);
            assert_eq!(doc.selected().unwrap().card, preview.card);
            let route = doc.drawing().element(&edge.id).unwrap();
            assert!(route.path().len() > 2);
            assert_eq!(route.points[0][0], preview.bounds.end()[0]);
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let out = dir.path().join("edited.canvas");
            let store = &canvas.worker.store;
            store.export(
                &store.open(id)?,
                &out,
                CanvasExportOptions::default(),
                &scope,
            )?;
            let updated: JsonCanvas = facet_json::from_str(&std::fs::read_to_string(out)?)?;
            assert_eq!(updated.edges, sample.edges);
            assert_eq!(updated.nodes[2].width, node.width + 12);
            assert_eq!(updated.nodes[2].y, node.y + 9);

            // At a fractional zoom this node has an integral rectangle and
            // a half-unit center. Snap the moving corner, then mirror it.
            let from = world(&canvas, preview.bounds.end());
            let [x, y] = preview.bounds.end();
            let to = world(&canvas, [x + 11.67, y + 8.19]);
            canvas.pointer_with(from, PointerButton::Primary, true, Modifiers::ALT);
            canvas.frame_with(vec![Event::PointerMoved(to)], Modifiers::ALT);
            let doc = &canvas.editor.doc;
            let resize = canvas.editor.gesture.as_ref().unwrap();
            let centered = resize.preview(doc, doc.selected().unwrap()).unwrap();
            let routed = resize
                .preview(doc, doc.drawing().element(&edge.id).unwrap())
                .unwrap();
            assert_eq!(centered.bounds.center(), preview.bounds.center());
            assert_eq!(centered.bounds.width, preview.bounds.width + 24.);
            assert_eq!(centered.bounds.height, preview.bounds.height + 16.);
            canvas.pointer_with(to, PointerButton::Primary, false, Modifiers::ALT);
            canvas.drain().await?;
            let doc = &canvas.editor.doc;
            assert_eq!(doc.selected().unwrap().bounds, centered.bounds);
            assert_eq!(
                doc.drawing().element(&edge.id).unwrap().points,
                routed.points
            );
            let output = dir.path().join("centered.canvas");
            let store = &canvas.worker.store;
            store.export(
                &store.open(id)?,
                &output,
                CanvasExportOptions::default(),
                &scope,
            )?;
            let projected: JsonCanvas = facet_json::from_str(&std::fs::read_to_string(output)?)?;
            assert_eq!(projected.nodes[2].width, node.width + 36);
            assert_eq!(projected.nodes[2].y, node.y + 1);
            assert_eq!(projected.edges, sample.edges);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn selecting_a_group_heading_and_curved_edge_edits_only_their_captions() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../excalidraw/tests/fixtures/jsoncanvas/sample.canvas");
            let input = std::fs::read_to_string(&path)?;
            let source: JsonCanvas = facet_json::from_str(&input)?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let snapshot = canvas.worker.store.import(&path)?;
            let id = snapshot.summary.id;
            canvas.editor = CanvasEditor::new(snapshot);
            canvas.frame(vec![]);
            canvas.key(Key::Num1, Modifiers::SHIFT);
            canvas.frame(vec![]);
            let group = &source.nodes[0];
            let edge = &source.edges[0];
            let arrow = canvas.editor.doc.drawing().element(&edge.id).unwrap();
            let route = arrow.path();
            let middle = route[route.len() / 2];
            for (target, point, title) in [
                (
                    &group.id,
                    [group.x as f64 + 32., group.y as f64 - 14.],
                    "Architecture",
                ),
                (&edge.id, middle, "Read"),
            ] {
                canvas.click(world(&canvas, point));
                assert_eq!(&canvas.editor.doc.selected().unwrap().id, target);
                canvas.key(Key::Enter, Modifiers::NONE);
                assert!(matches!(
                    canvas.editor.dialog,
                    Some(CanvasDialog::Text { edit: true, .. })
                ));
                canvas.key(Key::A, Modifiers::COMMAND);
                canvas.frame(vec![Event::Text(title.into())]);
                canvas.key(Key::Enter, Modifiers::NONE);
                canvas.frame(vec![]);
                assert_eq!(
                    canvas.editor.doc.selected().unwrap().text.as_deref(),
                    Some(title)
                );
            }
            // Viewing the shorter preview must not replace the original Markdown.
            let links = &source.nodes[3];
            let center = canvas
                .editor
                .doc
                .drawing()
                .element(&links.id)
                .unwrap()
                .bounds
                .center();
            canvas.click(world(&canvas, center));
            canvas.key(Key::Enter, Modifiers::NONE);
            let Some(CanvasDialog::Text {
                value, edit: true, ..
            }) = &canvas.editor.dialog
            else {
                eyre::bail!("Expected the original text in the editor");
            };
            assert_eq!(Some(value), links.text.as_ref());
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.frame(vec![]);
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let store = &canvas.worker.store;
            let out = dir.path().join("captions.canvas");
            store.export(
                &store.open(id)?,
                &out,
                CanvasExportOptions::default(),
                &scope,
            )?;
            let project: JsonCanvas = facet_json::from_str(&std::fs::read_to_string(&out)?)?;
            assert_eq!(project.nodes[0].label.as_deref(), Some("Architecture"));
            assert_eq!(project.edges[0].label.as_deref(), Some("Read"));
            assert_eq!(project.nodes[3], *links);
            assert_eq!(store.history(id)?.len(), 3);
            assert_eq!(std::fs::read_to_string(path)?, input);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

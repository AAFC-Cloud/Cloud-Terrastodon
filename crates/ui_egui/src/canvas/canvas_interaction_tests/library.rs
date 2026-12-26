use super::*;

#[test]
fn clicking_selection_in_export_hides_overlapping_text_and_keeps_the_bound_label() -> Result<()> {
    use crate::canvas::canvas_export_form::CanvasExportForm;
    use cloud_terrastodon_excalidraw::CanvasFormat;
    use cloud_terrastodon_excalidraw::CanvasRect;
    use eframe::egui::Shape;

    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let source = store.create("Overlap".parse()?, None, CanvasScene::blank()?)?;
    let source = store.apply(
        &source,
        &[
            CanvasAction::Text {
                at: [45., 34.],
                text: "Exclude".into(),
            },
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([20., 20.], [200., 90.]),
            },
            CanvasAction::Label {
                text: "Include".into(),
            },
        ],
    )?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let mut form = CanvasExportForm::default();
    form.choose_format(CanvasFormat::Png);
    let mut draw = |events| {
        let mut output = ctx.run_ui(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(745., 480.))),
                ..Default::default()
            },
            |ui| {
                assert!(form.show(ui, true, &source, &mut textures).is_none());
            },
        );
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                Shape::Text(text) => Some((text.galley.text().to_owned(), text.pos + vec2(4., 5.))),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let all = draw(vec![]);
    assert!(all.iter().any(|(label, _)| label == "Exclude"));
    let pos = all
        .iter()
        .find(|(label, _)| label == "Selection")
        .unwrap()
        .1;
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
    let selected = draw(vec![]);
    assert!(
        selected.iter().any(|(label, _)| label == "Include"),
        "{selected:?}"
    );
    assert!(
        !selected.iter().any(|(label, _)| label == "Exclude"),
        "{selected:?}"
    );
    Ok(())
}

#[test]
fn compact_export_shows_whole_preview_alongside_destination() -> Result<()> {
    use crate::canvas::canvas_export_form::CanvasExportForm;
    use cloud_terrastodon_excalidraw::CanvasFormat;
    use eframe::egui::Color32;
    use eframe::egui::ScrollArea;
    use eframe::egui::Shape;

    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let source = store.create("Release".parse()?, None, CanvasScene::blank()?)?;
    let source = store.apply(
        &source,
        &[CanvasAction::Text {
            at: [0., 0.],
            text: "For review".into(),
        }],
    )?;
    // Remaining content after shell, title and revision picker.
    for size in [vec2(338., 334.), vec2(558., 430.), vec2(980., 620.)] {
        for format in CanvasFormat::ALL {
            let ctx = Context::default();
            cloud_terrastodon_ui_shell::portal_typography::install(&ctx);
            let mut textures = CanvasTextures::default();
            let mut form = CanvasExportForm::default();
            form.choose_format(format);
            let frame = Rect::from_min_size(Pos2::ZERO, size);
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(frame),
                    ..Default::default()
                },
                |ui| {
                    ScrollArea::vertical().show(ui, |ui| {
                        assert!(form.show(ui, true, &source, &mut textures).is_none());
                    });
                },
            );
            output.textures_delta.clear();
            let mut paper = None;
            let mut destination = None;
            for clipped in output.shapes {
                match clipped.shape {
                    Shape::Rect(rect) if rect.fill == Color32::WHITE => paper = Some(rect.rect),
                    Shape::Text(text) if text.galley.text().starts_with("New file path") => {
                        destination = Some(text.galley.rect.translate(text.pos.to_vec2()));
                    }
                    _ => {}
                }
            }
            let paper = paper.expect("Missing preview");
            let destination = destination.expect("Missing destination");
            assert!(
                frame.contains_rect(paper)
                    && frame.contains_rect(destination)
                    && !paper.intersects(destination),
                "{size:?} {format:?} {paper:?} {destination:?}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn history_preview_and_export_follow_the_selected_revision_without_a_write() -> Result<()> {
    use crate::canvas::CanvasAddress;
    use crate::canvas::CanvasLibrary;
    use crate::canvas::CanvasView;
    use crate::canvas::canvas_export_form::CanvasExportForm;
    use crate::canvas::canvas_timeline::CanvasTimeline;
    use cloud_terrastodon_excalidraw::CanvasExportOptions;
    use cloud_terrastodon_excalidraw::CanvasExportRegion;
    use cloud_terrastodon_excalidraw::CanvasHistoryAction;
    use eframe::egui::Shape;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let store = CanvasStore::new(temp.path().to_owned());
            let blank = store.create("Past".parse()?, None, CanvasScene::blank()?)?;
            let one = store.apply(
                &blank,
                &[CanvasAction::Text {
                    at: [0., 0.],
                    text: "First".into(),
                }],
            )?;
            let head = store.apply(&one, &[CanvasAction::Duplicate { delta: [0., 72.] }])?;
            for width in [820., 456.] {
                let worker = CanvasWorker {
                    ctx: Context::default(),
                    store: store.clone(),
                    tracker: AppWorkTracker::new(),
                    scope: scope.clone(),
                };
                worker.ctx.options_mut(|o| o.warn_on_id_clash = true);
                let mut timeline = CanvasTimeline::default();
                let mut textures = CanvasTextures::default();
                let mut form = CanvasExportForm::default();
                let mut draw = |events, export| {
                    let mut action = None;
                    let mut result = worker.ctx.run_ui(
                        RawInput {
                            events,
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 540.))),
                            ..Default::default()
                        },
                        |ui| {
                            timeline.poll(ui, &worker, head.summary.id);
                            if export {
                                timeline.picker(ui, &worker, &head);
                                if let Some(source) = timeline.source(&head) {
                                    assert!(form.show(ui, true, source, &mut textures).is_none());
                                }
                            } else {
                                action = timeline.show(ui, &worker, &head, &mut textures, true);
                            }
                            textures.finish_pass(ui.ctx(), &store.assets());
                        },
                    );
                    result.textures_delta.clear();
                    let mut labels = Vec::new();
                    for clipped in result.shapes {
                        if let Shape::Text(text) = clipped.shape {
                            let label = text.galley.text();
                            assert!(!label.contains("use of widget ID"), "{label}");
                            if clipped.clip_rect.contains(text.pos + vec2(4., 4.)) {
                                labels.push((label.to_owned(), text.pos + vec2(4., 4.)));
                            }
                        }
                    }
                    let selected = timeline
                        .source(&head)
                        .map(|s| (s.summary.revision.number, s.summary.elements));
                    (labels, action, selected)
                };
                let click = |pos, pressed| {
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ]
                };
                let pos = timeout(Duration::from_secs(5), async {
                    loop {
                        let (labels, _, _) = draw(vec![], false);
                        if let Some((_, pos)) = labels.iter().find(|(s, _)| s.starts_with("r1    "))
                        {
                            break *pos;
                        }
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                })
                .await?;
                draw(click(pos, true), false);
                let (_, action, selected) = draw(click(pos, false), false);
                assert_eq!(action, None);
                assert_ne!(selected, Some((2, 2)));
                timeout(Duration::from_secs(5), async {
                    loop {
                        let (_, action, selected) = draw(vec![], false);
                        assert_eq!(action, None);
                        if selected == Some((1, 1)) {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(4)).await;
                    }
                })
                .await?;
                let (labels, _, selected) = draw(vec![], true);
                assert_eq!(selected, Some((1, 1)));
                assert!(labels.iter().any(|(s, _)| s == "Export r1"), "{labels:?}");
                let (_, field) = labels
                    .iter()
                    .find(|(s, _)| s.starts_with("New file path"))
                    .unwrap();
                draw(click(*field, true), true);
                draw(click(*field, false), true);
                draw(vec![Event::Text("First draft".into())], true);
                assert_eq!(store.open(head.summary.id)?.summary, head.summary);
                draw(vec![], false);
                let (labels, _, _) = draw(vec![], false);
                let (_, pos) = labels.iter().find(|(s, _)| s == "Restore r1").unwrap();
                draw(click(*pos, true), false);
                assert_eq!(
                    draw(click(*pos, false), false).1,
                    Some(CanvasHistoryAction::Restore(1))
                );
                // The selected revision describes History and Export. Returning
                // to Editor still addresses the unchanged live drawing.
                let id = head.summary.id;
                let mut library = CanvasLibrary::new(store.clone());
                let mut editor = CanvasEditor::new(head.clone());
                editor.timeline = timeline;
                editor.export = form;
                library.editors.insert(id, editor);
                assert_eq!(
                    library.address(&CanvasView::History.target(id)),
                    Some(CanvasAddress::Show {
                        id,
                        revision: Some(1)
                    })
                );
                assert_eq!(
                    library.address(&CanvasView::Export.target(id)),
                    Some(CanvasAddress::Export {
                        id,
                        revision: 1,
                        path: "First draft.excalidraw".into(),
                        options: Default::default(),
                    })
                );
                assert_eq!(
                    library.address(&CanvasView::Editor.target(id)),
                    Some(CanvasAddress::Show { id, revision: None })
                );
                let export = library.address(&CanvasView::Export.target(id));
                let entry = library.editors.get_mut(&id).unwrap();
                entry.error = Some("Image could not be read".into());
                entry.tool = CanvasTool::Hand;
                entry.timeline.current_view = true;
                for _ in 0..2 {
                    assert_eq!(
                        library.window_route(&format!("{id}/zen"))?,
                        CanvasView::Editor.target(id)
                    );
                    let (_, request) = library.pending_route.take().unwrap();
                    request.open(library.editors.get_mut(&id).unwrap())?;
                }
                let entry = library.editors.get_mut(&id).unwrap();
                assert!(entry.zen);
                entry.last_visible -= Duration::from_secs(60);
                entry.visible_last_pass = true;
                library.receive(&worker);
                assert!(library.editors.contains_key(&id));
                // A hidden editor can now release the heavy scene without
                // losing the form, notice or earlier-revision selection.
                library.receive(&worker);
                assert!(!library.editors.contains_key(&id));
                library.ensure(&worker.ctx, id);
                timeout(Duration::from_secs(5), async {
                    while !library.editors.contains_key(&id) {
                        library.receive(&worker);
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                let reopened = &library.editors[&id];
                assert_eq!(reopened.tool, CanvasTool::Hand);
                assert!(reopened.zen);
                assert_eq!(reopened.error.as_deref(), Some("Image could not be read"));
                assert!(reopened.timeline.current_view);
                assert!(reopened.timeline.source(&head).is_none());
                assert_eq!(library.address(&CanvasView::Export.target(id)), export);
                assert!(
                    library
                        .window_route(&format!("{id}/zen/something"))
                        .is_err()
                );
                let target = library.window_route(&format!("{id}/zen/off"))?;
                assert_eq!(target, CanvasView::Editor.target(id));
                let (_, request) = library.pending_route.take().unwrap();
                request.open(library.editors.get_mut(&id).unwrap())?;
                assert!(!library.editors[&id].zen);
                // An explicit editor export targets the current drawing.
                // Keep the filename, even when restoring a historic form.
                let target = library.window_route(&format!("{id}/export/png"))?;
                assert_eq!(target, CanvasView::Export.target(id));
                assert!(
                    library
                        .window_route(&format!("{id}/export/png/draft.png"))
                        .is_err()
                );
                let (drawing, request) = library.pending_route.take().unwrap();
                assert_eq!(drawing, id);
                request.open(library.editors.get_mut(&id).unwrap())?;
                assert_eq!(
                    library.address(&target),
                    Some(CanvasAddress::Export {
                        id,
                        revision: head.summary.revision.number,
                        path: "First draft.png".into(),
                        options: CanvasExportOptions {
                            scale: Some(1.),
                            ..Default::default()
                        }
                    })
                );
                assert!(
                    library
                        .window_route(&format!("{id}/export/canvas/selection"))
                        .is_err()
                );
                let Err(error) = library.window_route(&format!("{id}/export/unknown/nonsense"))
                else {
                    panic!("Expected an unknown format diagnostic")
                };
                assert!(error.to_string().contains("export/png"));
                for (route, region) in [
                    ("svg/view", CanvasExportRegion::View),
                    ("svg/selection", CanvasExportRegion::Selection),
                    ("png", CanvasExportRegion::Selection),
                    ("svg/all", CanvasExportRegion::All),
                ] {
                    let target = library.window_route(&format!("{id}/export/{route}"))?;
                    let (_, request) = library.pending_route.take().unwrap();
                    request.open(library.editors.get_mut(&id).unwrap())?;
                    assert_eq!(
                        library.address(&target),
                        Some(CanvasAddress::Export {
                            id,
                            revision: head.summary.revision.number,
                            path: if route == "png" {
                                "First draft.png"
                            } else {
                                "First draft.svg"
                            }
                            .into(),
                            options: CanvasExportOptions {
                                region,
                                scale: Some(1.),
                                ..Default::default()
                            }
                        })
                    );
                }
                assert_eq!(
                    store.open(id)?.summary.revision.number,
                    head.summary.revision.number
                );
                worker.tracker.finish(&scope).await?;
            }
            Ok(())
        })
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn close_flushes_a_pending_view_and_preserves_an_edit_during_conflict_recovery() -> Result<()>
{
    use crate::canvas::canvas_close::CanvasClose;
    use crate::canvas::canvas_dialog::CanvasDialog;
    use crate::canvas::canvas_library::CanvasLibrary;
    use cloud_terrastodon_excalidraw::CanvasRaster;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let Drawing {
                mut editor, worker, ..
            } = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let id = editor.summary.id;
            let mut library = CanvasLibrary::new(worker.store.clone());
            let (release, wait) = std::sync::mpsc::sync_channel(1);
            editor.paste_from(&worker, [20., 30.], move || {
                wait.recv_timeout(Duration::from_secs(8))?;
                CanvasRaster::from_rgba(4, 2, [12, 36, 201, 255].repeat(8))
            });
            editor.finish(&worker);
            editor.zoom(1.75, Some([133., 211.]));
            let saved_view = editor.doc.viewport;
            library.editors.insert(id, editor);
            assert!(library.has_draft());
            assert_eq!(library.prepare_close(&worker), CanvasClose::Saving);
            release.send(())?;
            let finish = async |library: &mut CanvasLibrary| {
                timeout(Duration::from_secs(10), async {
                    loop {
                        let status = library.prepare_close(&worker);
                        if status != CanvasClose::Saving {
                            break status;
                        }
                        tokio::time::sleep(Duration::from_millis(3)).await;
                    }
                })
                .await
            };
            assert_eq!(finish(&mut library).await?, CanvasClose::Ready);
            assert!(!library.has_draft());
            let reopened = worker.store.open(id)?;
            assert_eq!(reopened.summary.viewport, saved_view);
            assert_eq!(reopened.summary.revision.number, 1);
            assert_eq!(reopened.summary.elements, 1);
            let mut editor = library.editors.remove(&id).unwrap();
            editor.text([0., 0.], false);
            if let Some(CanvasDialog::Text { value, .. }) = &mut editor.dialog {
                value.push_str("Keep this");
            }
            library.editors.insert(id, editor);
            assert!(library.has_draft());
            assert_eq!(library.prepare_close(&worker), CanvasClose::Review(id));
            let external = worker.store.apply(&reopened, &[CanvasAction::Delete])?;
            let editor = library.editors.get_mut(&id).unwrap();
            editor.dialog = None;
            editor.act(CanvasAction::Text {
                at: [0., 0.],
                text: "Keep this".into(),
            });
            let draft = editor.doc.clone();
            assert_eq!(finish(&mut library).await?, CanvasClose::Review(id));
            assert!(library.editors[&id].conflict.is_some());
            // An invalid viewport fails publication. The actual draft must survive.
            let mut invalid = draft.clone();
            invalid.viewport.zoom = 0.;
            library.save_copy(&worker, "Invalid".parse()?, invalid, Some(id));
            timeout(Duration::from_secs(5), async {
                while library.job.is_some() {
                    assert!(library.receive(&worker).is_none());
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(library.error.is_some());
            assert_eq!(library.prepare_close(&worker), CanvasClose::Review(id));
            library.save_copy(
                &worker,
                "Recovered drawing".parse()?,
                draft.clone(),
                Some(id),
            );
            let copied = timeout(Duration::from_secs(5), async {
                loop {
                    if let Some(copy) = library.receive(&worker) {
                        break copy;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(!library.editors.contains_key(&id));
            let recovered = worker.store.open(copied)?;
            assert!(recovered.document.same_content(&draft));
            assert_eq!(recovered.summary.revision.number, 0);
            assert_eq!(recovered.summary.viewport, saved_view);
            assert_eq!(recovered.summary.elements, 2);
            assert_eq!(worker.store.open(id)?.summary, external.summary);
            assert_eq!(library.prepare_close(&worker), CanvasClose::Ready);
            worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn filtered_overview_and_hover_preview_keep_the_saved_crop() -> Result<()> {
    use crate::canvas::CanvasLibrary;
    use crate::canvas::canvas_painter::zoom_label;
    use cloud_terrastodon_excalidraw::CanvasViewport;
    use eframe::egui::Shape;
    assert_eq!(zoom_label(0.00002), "<0.1%");
    assert_eq!(zoom_label(0.0349), "3.5%");
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let store = CanvasStore::new(temp.path().to_owned());
            let other = store.create("First".parse()?, None, CanvasScene::blank()?)?;
            let blank = store.create("Saved detail".parse()?, None, CanvasScene::blank()?)?;
            let viewport = CanvasViewport {
                center: [1040., -560.],
                zoom: 1.25,
                size: [220., 124.],
            };
            let drawing = store.apply(
                &blank,
                &[
                    CanvasAction::Text {
                        at: [0., 0.],
                        text: "OUTSIDE".into(),
                    },
                    CanvasAction::Text {
                        at: [1010., -575.],
                        text: "INSIDE".into(),
                    },
                    CanvasAction::View { viewport },
                ],
            )?;
            let id = drawing.summary.id;
            let mut library = CanvasLibrary::new(store.clone());
            library.rows = vec![other.summary, drawing.summary.clone()];
            library.editors.insert(id, CanvasEditor::new(drawing));
            library.search = "  DETAIL ".into();
            let worker = CanvasWorker {
                ctx: Context::default(),
                store,
                tracker: AppWorkTracker::new(),
                scope: scope.clone(),
            };
            worker.ctx.global_style_mut(|style| {
                style.animation_time = 0.;
                style.interaction.tooltip_delay = 0.;
                style.interaction.show_tooltips_only_when_still = false;
            });
            let mut draw = |events| {
                let mut out = worker.ctx.run_ui(
                    RawInput {
                        events,
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(820., 650.))),
                        ..Default::default()
                    },
                    |ui| {
                        assert!(library.overview(ui, &worker, true).is_none());
                    },
                );
                out.textures_delta.clear();
                out.shapes
                    .into_iter()
                    .filter_map(|primitive| match primitive.shape {
                        Shape::Text(t) => {
                            Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            draw(vec![]);
            let row = draw(vec![]);
            assert!(row.iter().any(|(t, _)| t.starts_with("125%")));
            assert!(!row.iter().any(|(t, _)| t == "First" || t == "OUTSIDE"));
            let small = row.iter().find(|(t, _)| t == "INSIDE").unwrap().1;
            draw(vec![Event::PointerMoved(small.center())]);
            draw(vec![]);
            let expanded = draw(vec![]);
            assert!(expanded.iter().any(|(t, _)| t == "Last view at 125%"));
            assert!(
                expanded
                    .iter()
                    .any(|(t, r)| t == "INSIDE" && r.width() > small.width() * 2.)
            );
            assert!(
                !expanded
                    .iter()
                    .any(|(t, _)| t == "OUTSIDE" || t.contains("use of widget ID"))
            );
            assert_eq!(library.editors[&id].doc.viewport, viewport);
            worker.tracker.finish(&scope).await?;
            Ok(())
        })
        .await
}

#[tokio::test]
async fn overview_rows_are_clickable_without_double_registering_widgets() -> Result<()> {
    use crate::canvas::canvas_library::CanvasLibrary;
    use crate::canvas::canvas_view::CanvasView;
    use crate::portal_tab_open::PortalTabOpen;
    use eframe::egui::Shape;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut library = CanvasLibrary::new(CanvasStore::new(temp.path().to_owned()));
            for title in ["First drawing", "Second drawing", "Last drawing"] {
                let snapshot = library
                    .store
                    .create(title.parse()?, None, CanvasScene::blank()?)?;
                library.rows.push(snapshot.summary.clone());
                library
                    .editors
                    .insert(snapshot.summary.id, CanvasEditor::new(snapshot));
            }
            let first = CanvasView::Editor.target(library.rows[0].id);
            let second = CanvasView::Editor.target(library.rows[1].id);
            for width in [820., 456.] {
                let worker = CanvasWorker {
                    ctx: Context::default(),
                    store: library.store.clone(),
                    tracker: AppWorkTracker::new(),
                    scope: scope.clone(),
                };
                worker.ctx.options_mut(|o| o.warn_on_id_clash = true);
                let mut draw = |events| {
                    let mut opened = None;
                    let mut output = worker.ctx.run_ui(
                        RawInput {
                            events,
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 680.))),
                            ..Default::default()
                        },
                        |ui| {
                            if let Some(request) = library.overview(ui, &worker, true) {
                                opened = Some(request);
                            }
                        },
                    );
                    output.textures_delta.clear();
                    let mut titles = Vec::new();
                    for primitive in output.shapes {
                        if let Shape::Text(text) = primitive.shape {
                            let label = text.galley.text();
                            assert!(!label.contains("use of widget ID"), "{label}");
                            if label.ends_with(" drawing") {
                                titles.push(text.pos + vec2(8., 6.));
                            }
                        }
                    }
                    (opened, titles)
                };
                draw(vec![]);
                let (_, titles) = draw(vec![]);
                assert_eq!(titles.len(), 3);
                for (button, pos, expected) in [
                    (
                        PointerButton::Primary,
                        titles[0],
                        PortalTabOpen::Current(first.clone()),
                    ),
                    (
                        PointerButton::Middle,
                        pos2(52., titles[1].y),
                        PortalTabOpen::Background(second.clone()),
                    ),
                ] {
                    let event = |pressed| {
                        vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                button,
                                pressed,
                                modifiers: Modifiers::NONE,
                            },
                        ]
                    };
                    assert!(draw(event(true)).0.is_none());
                    assert_eq!(draw(event(false)).0, Some(expected));
                }
                worker.tracker.finish(&scope).await?;
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn opening_an_old_preview_follows_the_cli_view_and_keeps_real_edits_protected() -> Result<()>
{
    use crate::canvas::canvas_library::CanvasLibrary;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let id = canvas.editor.summary.id;
            let snapshot = canvas.worker.store.open(id)?;
            let mut viewport = snapshot.document.viewport;
            viewport.center = [160., 60.];
            viewport.zoom = 0.65;
            let external = canvas
                .worker
                .store
                .apply(&snapshot, &[CanvasAction::View { viewport }])?;
            // Opening Editor from the cached Overview only changes size.
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            assert!(canvas.editor.clean());
            assert_eq!(canvas.worker.store.summary(id)?, external.summary);
            canvas.editor.error = Some("An earlier import failed".into());
            canvas.editor.locked = true;
            let worker = canvas.worker;
            let mut library = CanvasLibrary::new(worker.store.clone());
            library.editors.insert(id, canvas.editor);
            let target = crate::canvas::CanvasView::Editor.target(id);
            library.refresh_visible(&worker.ctx, &target, false);
            assert!(library.editors[&id].head.pending());
            assert!(!library.inventory.pending());
            assert!(!library.roots.pending());
            timeout(Duration::from_secs(6), async {
                while library
                    .editors
                    .get(&id)
                    .is_some_and(|editor| editor.head.pending())
                {
                    library.receive(&worker);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(!library.editors.contains_key(&id));
            library.ensure(&worker.ctx, id);
            timeout(Duration::from_secs(6), async {
                while !library.editors.contains_key(&id) {
                    library.receive(&worker);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert_eq!(library.editors[&id].doc.viewport, viewport);
            assert!(library.editors[&id].locked);
            assert_eq!(
                library.editors[&id].error.as_deref(),
                Some("An earlier import failed")
            );
            let mut different_size = external.document.clone();
            different_size.viewport.size = [888., 500.];
            worker.store.save_editor_view(&external, different_size)?;
            library.refresh_visible(&worker.ctx, &target, false);
            timeout(Duration::from_secs(6), async {
                while library
                    .editors
                    .get(&id)
                    .is_some_and(|editor| editor.head.pending())
                {
                    library.receive(&worker);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            // Steady frames do not re-read the head until the next interval.
            for _ in 0..120 {
                library.refresh_visible(&worker.ctx, &target, false);
                assert!(!library.editors[&id].head.pending());
            }
            assert_eq!(library.editors[&id].doc.viewport, viewport);
            worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn each_visible_resource_reads_its_own_metadata_and_keeps_errors_local() -> Result<()> {
    use crate::canvas::CanvasLibrary;
    use crate::canvas::CanvasView;
    use crate::portal_page::PortalPage;
    use crate::portal_tab_target::PortalTabTarget;
    use cloud_terrastodon_excalidraw::CanvasId;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let store = CanvasStore::new(dir.path().to_owned());
            let mut canvas = Drawing::new(&scope, store.clone())?;
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let worker = canvas.worker;
            let id = canvas.editor.summary.id;
            let mut library = CanvasLibrary::new(store.clone());
            library.editors.insert(id, canvas.editor);
            let damaged = store
                .directory
                .join("documents")
                .join(CanvasId::new().to_string());
            std::fs::create_dir(&damaged)?;
            std::fs::write(damaged.join("head.json"), b"incomplete")?;
            std::fs::write(store.directory.join("folders.json"), b"incomplete")?;
            let settle = async |library: &mut CanvasLibrary| {
                timeout(Duration::from_secs(5), async {
                    while library.inventory.pending()
                        || library.roots.pending()
                        || library.editors.values().any(|editor| editor.head.pending())
                    {
                        library.receive(&worker);
                        tokio::task::yield_now().await;
                    }
                })
                .await
            };
            library.refresh_visible(&worker.ctx, &CanvasView::History.target(id), false);
            assert!(!library.editors[&id].head.pending());
            // A just-loaded scene or completed save already read the head.
            library.editors.get_mut(&id).unwrap().head = Default::default();
            library.refresh_visible(&worker.ctx, &CanvasView::History.target(id), false);
            assert!(library.editors[&id].head.pending());
            assert!(!library.inventory.pending() && !library.roots.pending());
            settle(&mut library).await?;
            assert!(library.rows.is_empty() && library.read_errors.is_empty());
            assert!(library.editors[&id].head.error.is_none());

            library.refresh_visible(
                &worker.ctx,
                &PortalTabTarget::Page(PortalPage::Excalidraw),
                false,
            );
            assert!(library.inventory.pending() && !library.roots.pending());
            settle(&mut library).await?;
            assert_eq!(library.rows.len(), 1);
            assert_eq!(library.rows[0].id, id);
            assert_eq!(library.read_errors.len(), 1);
            assert!(library.roots.error.is_none());

            library.refresh_visible(&worker.ctx, &PortalTabTarget::CanvasFolders, false);
            assert!(library.roots.pending() && !library.inventory.pending());
            settle(&mut library).await?;
            assert!(library.roots.error.is_some());
            assert!(library.error.is_none() && library.scanning.is_none());
            assert_eq!(library.rows.len(), 1);

            // An edit arriving during a metadata read must keep the live editor
            // and protect in-progress input.
            let now = store.open(id)?;
            store.apply(
                &now,
                &[CanvasAction::Text {
                    at: [40., 40.],
                    text: "External".into(),
                }],
            )?;
            library.editors.get_mut(&id).unwrap().head = Default::default();
            library.refresh_visible(&worker.ctx, &CanvasView::Export.target(id), false);
            let editor = library.editors.get_mut(&id).unwrap();
            assert!(editor.head.pending());
            editor.text([0., 0.], false);
            settle(&mut library).await?;
            assert!(library.editors[&id].dialog.is_some());
            assert!(library.editors[&id].doc.drawing().elements.is_empty());
            worker.tracker.finish(&scope).await
        })
        .await
}

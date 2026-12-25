use super::canvas_editor::CanvasEditor;
use super::canvas_painter::CanvasPainter;
use super::canvas_textures::CanvasTextures;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use crate::agent_chat::AgentChatAttachment;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasScene;
use cloud_terrastodon_excalidraw::CanvasStore;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::FullOutput;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::Vec2;
use eframe::egui::pos2;
use eframe::egui::vec2;
use eyre::Result;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use tokio::time::timeout;

struct Drawing {
    editor: CanvasEditor,
    worker: CanvasWorker,
    textures: CanvasTextures,
    size: Vec2,
    area: Rect,
    time: f64,
}

impl Drawing {
    fn new(scope: &CancellationScope, store: CanvasStore) -> Result<Self> {
        let snapshot = store.create("Headless".into(), None, CanvasScene::blank()?)?;
        let worker = CanvasWorker {
            ctx: Context::default(),
            store,
            tracker: AppWorkTracker::new(),
            scope: scope.clone(),
        };
        let mut canvas = Self {
            worker,
            editor: CanvasEditor::new(snapshot),
            textures: CanvasTextures::default(),
            size: vec2(1024., 760.),
            area: Rect::NOTHING,
            time: 0.,
        };
        canvas.frame(Vec::new());
        canvas.frame(Vec::new());
        Ok(canvas)
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.frame_with(events, Modifiers::NONE)
    }

    fn frame_with(&mut self, mut events: Vec<Event>, modifiers: Modifiers) -> FullOutput {
        events.insert(0, Event::ModifiersChanged(modifiers));
        self.time += 0.075;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let ctx = &self.worker.ctx;
        AgentChatAttachment::note_paste_shortcut(ctx, &raw);
        self.editor.poll(ctx, &mut self.textures);
        let mut output = ctx.run_ui(raw, |ui| {
            self.area = self.editor.draw(ui, &self.worker, &mut self.textures);
        });
        output.textures_delta.clear();
        output
    }

    fn key(&mut self, key: Key, mods: Modifiers) {
        self.frame(
            [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key,
                    pressed,
                    physical_key: Some(key),
                    modifiers: mods,
                    repeat: false,
                })
                .collect(),
        );
    }

    fn pointer(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }

    fn click(&mut self, pos: Pos2) {
        self.pointer(pos, PointerButton::Primary, true);
        self.pointer(pos, PointerButton::Primary, false);
    }

    fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
        self.pointer(from, button, true);
        self.frame(vec![Event::PointerMoved(from.lerp(to, 0.5))]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.pointer(to, button, false);
    }

    async fn drain(&mut self) -> Result<()> {
        timeout(Duration::from_secs(12), async {
            loop {
                self.worker.tracker.prune()?;
                self.editor.poll(&self.worker.ctx, &mut self.textures);
                if !self.editor.saving && self.worker.tracker.is_empty()? {
                    break;
                }
                tokio::task::yield_now().await;
            }
            eyre::Ok(())
        })
        .await??;
        assert!(self.editor.conflict.is_none(), "{:?}", self.editor.conflict);
        assert!(self.editor.error.is_none(), "{:?}", self.editor.error);
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Real editor queue and headless frames while preparing twelve 4K images."]
async fn burst_pastes_keep_the_surface_interactive() -> Result<()> {
    use super::canvas_benchmark::screenshot;
    use std::hint::black_box;
    use std::time::Instant;
    CancellationToken::new().with_async_scope(async |scope| {
        let temp=tempfile::tempdir()?;
        let mut canvas=Drawing::new(&scope,CanvasStore::new(temp.path().to_owned()))?;
        let clock=Instant::now();
        let mut samples=Vec::new();
        let mut first=None;
        let mut submitted=0;
        let mut maximum=0;
        let mut frames=0;
        for i in 0..12 {
            let center=[(i%4) as f64*808.,(i/4) as f64*460.];
            canvas.editor.paste_from(&canvas.worker,center,move ||screenshot(i));
            canvas.editor.finish(&canvas.worker);
        }
        let enqueue=clock.elapsed();
        canvas.editor.zoom(0.25,None);
        loop {
            let ms=clock.elapsed().as_millis();
            eyre::ensure!(ms<120_000,"Image queue stalled");
            let mut view=canvas.editor.doc.viewport;
            view.center=[1212.+(ms as f64/280.).sin()*180.,460.];
            canvas.editor.view(view);
            let start=Instant::now();
            let mut output=canvas.worker.ctx.run_ui(RawInput {
                screen_rect:Some(Rect::from_min_size(Pos2::ZERO,canvas.size)),
                max_texture_side:Some(4096),
                ..Default::default()
            },|ui| {
                canvas.editor.poll(&canvas.worker.ctx,&mut canvas.textures);
                canvas.editor.draw(ui,&canvas.worker,&mut canvas.textures);
            });
            let bytes:usize=output.textures_delta.set.iter()
                .filter(|(id,_)|**id!=eframe::egui::TextureId::default())
                .flat_map(|(_,deltas)|deltas)
                .map(|delta|delta.image.size().into_iter().product::<usize>()*delta.image.bytes_per_pixel())
                .sum();
            output.textures_delta.clear();
            black_box(canvas.worker.ctx.tessellate(output.shapes,output.pixels_per_point));
            samples.push(start.elapsed().as_secs_f64()*1000.);
            submitted+=bytes;
            maximum=maximum.max(bytes);
            frames+=1;
            if canvas.editor.pastes.iter().any(|paste|paste.visible()) || !canvas.editor.doc.drawing().elements.is_empty(){
                first.get_or_insert(clock.elapsed());
            }
            if !canvas.editor.busy && !canvas.editor.saving && canvas.textures.settled(){break;}
            tokio::time::sleep(Duration::from_millis(12)).await;
        }
        let total=clock.elapsed();
        canvas.drain().await?;
        assert_eq!(canvas.editor.doc.drawing().elements.len(),12);
        assert_eq!(canvas.editor.summary.revision.number,12);
        assert_eq!(canvas.textures.source_decodes,0);
        let saved=canvas.worker.store.open(canvas.editor.summary.id)?;
        assert_eq!(saved.document.drawing().elements.len(),12);
        samples.sort_by(f64::total_cmp);
        println!("CTCANVAS burst=12 enqueue_ms={:.2} first_visible_ms={:.2} elapsed_s={:.2} frames={frames} p50_ms={:.3} p95_ms={:.3} max_ms={:.3} submitted_mib={:.2} max_frame_mib={:.2} resident_mib={:.2}",
            enqueue.as_secs_f64()*1000.,first.unwrap().as_secs_f64()*1000.,total.as_secs_f64(),
            samples[frames/2],samples[frames*95/100],samples[frames-1],
            submitted as f64/1048576.,maximum as f64/1048576.,canvas.textures.bytes as f64/1048576.);
        canvas.worker.tracker.finish(&scope).await
    }).await
}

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
            canvas.editor.paste_from(&canvas.worker, at[1], move || {
                CanvasRaster::from_rgba(1280, 720, colors[1].repeat(1280 * 720))
            });
            canvas.editor.finish(&canvas.worker);
            canvas.editor.zoom(2., None);
            // The first capture is held back. The second can already be drawn
            // while the writer waits to commit in gesture order.
            timeout(Duration::from_secs(10), async {
                loop {
                    canvas.frame(vec![]);
                    if canvas.editor.pastes.get(1).is_some_and(|p| p.visible()) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(4)).await;
                }
            })
            .await?;
            assert!(canvas.editor.doc.drawing().elements.is_empty());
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
async fn history_preview_and_export_follow_the_selected_revision_without_a_write() -> Result<()> {
    use super::CanvasAddress;
    use super::CanvasLibrary;
    use super::CanvasView;
    use super::canvas_export_form::CanvasExportForm;
    use super::canvas_timeline::CanvasTimeline;
    use cloud_terrastodon_excalidraw::CanvasHistoryAction;
    use eframe::egui::Shape;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let store = CanvasStore::new(temp.path().to_owned());
            let blank = store.create("Past".into(), None, CanvasScene::blank()?)?;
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
                                    assert!(
                                        form.show(ui, true, source, &store.assets(), &mut textures)
                                            .is_none()
                                    );
                                }
                            } else {
                                action = timeline.show(ui, &worker, &head, &mut textures, true);
                            }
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
                worker.tracker.finish(&scope).await?;
            }
            Ok(())
        })
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn close_flushes_a_pending_view_and_preserves_an_edit_during_conflict_recovery() -> Result<()>
{
    use super::canvas_close::CanvasClose;
    use super::canvas_dialog::CanvasDialog;
    use super::canvas_library::CanvasLibrary;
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
            // An invalid name fails publication. The actual draft must survive.
            library.save_copy(&worker, " ".into(), draft.clone(), Some(id));
            timeout(Duration::from_secs(5), async {
                while library.job.is_some() {
                    assert!(library.receive(&worker).is_none());
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(library.error.is_some());
            assert_eq!(library.prepare_close(&worker), CanvasClose::Review(id));
            library.save_copy(&worker, "Recovered drawing".into(), draft.clone(), Some(id));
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
async fn overview_rows_are_clickable_without_double_registering_widgets() -> Result<()> {
    use super::canvas_library::CanvasLibrary;
    use super::canvas_view::CanvasView;
    use crate::portal_tab_open::PortalTabOpen;
    use eframe::egui::Shape;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut library = CanvasLibrary::new(CanvasStore::new(temp.path().to_owned()));
            for title in ["First drawing", "Second drawing", "Last drawing"] {
                let snapshot = library
                    .store
                    .create(title.into(), None, CanvasScene::blank()?)?;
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
                            if let Some(request) = library.overview(ui, &worker) {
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
async fn connections_follow_live_drags_and_ctrl_releases_an_endpoint() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let primary = PointerButton::Primary;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(130., 250.), pos2(290., 350.), primary);
            canvas.key(Key::O, Modifiers::NONE);
            canvas.drag(pos2(640., 250.), pos2(800., 350.), primary);
            canvas.key(Key::A, Modifiers::NONE);
            canvas.drag(pos2(286., 299.), pos2(641., 300.), primary);
            let doc = &canvas.editor.doc;
            let arrow = doc.selected().unwrap();
            assert_eq!(arrow.kind, CanvasElementKind::Arrow);
            assert!(arrow.bindings.iter().all(Option::is_some));
            let start = arrow.points[0];
            let end = arrow.points[1];
            let origin = pos2(180., 280.);
            let moved = origin + vec2(25., 40.);
            canvas.pointer(origin, primary, true);
            canvas.frame(vec![Event::PointerMoved(moved)]);
            let doc = &canvas.editor.doc;
            let gesture = canvas.editor.gesture.as_ref().unwrap();
            let predicted = gesture.preview(doc, &doc.drawing().elements[2]).unwrap();
            assert_eq!(predicted.points[0], [start[0] + 25., start[1] + 40.]);
            assert_eq!(predicted.points[1], end);
            canvas.pointer(moved, primary, false);
            assert_eq!(
                canvas.editor.doc.drawing().elements[2].points,
                predicted.points
            );
            canvas.click(pos2(475., 320.));
            assert_eq!(
                canvas.editor.doc.selected().unwrap().kind,
                CanvasElementKind::Arrow
            );
            canvas.pointer(pos2(634., 300.), primary, true);
            let release = pos2(641., 303.);
            let mods = Modifiers::CTRL | Modifiers::COMMAND;
            canvas.frame_with(
                vec![
                    Event::PointerMoved(release),
                    Event::PointerButton {
                        pos: release,
                        button: primary,
                        pressed: false,
                        modifiers: mods,
                    },
                ],
                mods,
            );
            let selected = canvas.editor.doc.selected().unwrap();
            assert!(selected.bindings[0].is_some());
            assert!(selected.bindings[1].is_none());
            canvas.drag(release, pos2(633., 300.), primary);
            assert!(canvas.editor.doc.selected().unwrap().bindings[1].is_some());
            canvas.drain().await?;
            let reopened = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(reopened.document.drawing(), canvas.editor.doc.drawing());
            assert_eq!(reopened.summary.revision.number, 6);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.drawing().elements[2].bindings[1].is_none());
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn opening_an_old_preview_follows_the_cli_view_and_keeps_real_edits_protected() -> Result<()>
{
    use super::canvas_library::CanvasLibrary;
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
            let worker = canvas.worker;
            let mut library = CanvasLibrary::new(worker.store.clone());
            library.editors.insert(id, canvas.editor);
            library.refresh_visible(&worker.ctx);
            timeout(Duration::from_secs(6), async {
                while library.inventory.is_some() {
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
            let mut different_size = external.document.clone();
            different_size.viewport.size = [888., 500.];
            worker.store.save_editor_view(&external, different_size)?;
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Ok((worker.store.list()?, Ok(vec![]))))?;
            library.inventory = Some(rx);
            library.receive(&worker);
            assert_eq!(library.editors[&id].doc.viewport, viewport);
            worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn portable_paste_and_failed_cut_use_the_editor_queue_without_os_clipboard_access()
-> Result<()> {
    use super::canvas_change::CanvasChange;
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
                    canvas.editor.poll(&canvas.worker.ctx, &mut canvas.textures);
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

#[tokio::test]
async fn bound_text_edits_drag_previews_and_arrow_labels_use_the_same_selection() -> Result<()> {
    use super::canvas_dialog::CanvasDialog;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let primary = PointerButton::Primary;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(120., 250.), pos2(320., 350.), primary);
            let owner = canvas.editor.doc.selected().unwrap().id.clone();
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(matches!(canvas.editor.dialog, Some(CanvasDialog::Label { .. })));
            assert!(!canvas.editor.has_draft());
            canvas.frame(vec![Event::Text("Deploy".into())]);
            assert!(canvas.editor.has_draft());
            canvas.frame_with([true, false].into_iter().map(|pressed| Event::Key {
                key: Key::Enter, physical_key: Some(Key::Enter), pressed, repeat: false, modifiers: Modifiers::SHIFT,
            }).collect(), Modifiers::SHIFT);
            canvas.frame(vec![Event::Text("to staging".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(canvas.editor.dialog.is_none());
            canvas.frame(vec![]);
            let doc = &canvas.editor.doc;
            let label = doc.drawing().label_for(&owner).unwrap();
            assert_eq!(label.text.as_deref(), Some("Deploy\nto staging"));
            let bounds = label.bounds;
            let start = pos2(220., 300.);
            let end = start + vec2(60., 32.);
            canvas.pointer(start, primary, true);
            canvas.frame(vec![Event::PointerMoved(end)]);
            let doc = &canvas.editor.doc;
            let preview = canvas.editor.gesture.as_ref().unwrap().preview(doc, doc.drawing().label_for(&owner).unwrap()).unwrap();
            assert_eq!(preview.bounds, bounds.translated([60., 32.]));
            canvas.pointer(end, primary, false);
            assert_eq!(canvas.editor.doc.drawing().label_for(&owner), Some(&preview));
            canvas.time += 0.7;
            canvas.click(end);
            canvas.click(end);
            assert!(matches!(&canvas.editor.dialog, Some(CanvasDialog::Label { original, .. }) if original == "Deploy\nto staging"));
            assert!(!canvas.editor.has_draft());
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.frame(vec![]);
            assert!(canvas.editor.dialog.is_none());
            canvas.key(Key::A, Modifiers::NONE);
            canvas.drag(pos2(381., 332.), pos2(810., 332.), primary);
            let arrow = canvas.editor.doc.selected().unwrap().id.clone();
            canvas.key(Key::T, Modifiers::NONE);
            canvas.click(pos2(590., 332.));
            assert!(matches!(canvas.editor.dialog, Some(CanvasDialog::Label { .. })));
            assert_eq!(canvas.editor.doc.selected().unwrap().id, arrow);
            canvas.frame(vec![Event::Text("Verify".into())]);
            assert!(matches!(&canvas.editor.dialog, Some(CanvasDialog::Label { value, .. }) if value == "Verify"));
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            let doc = &canvas.editor.doc;
            let label = doc.drawing().label_for(&arrow).unwrap();
            assert!(label.label.as_ref().unwrap().on_arrow);
            assert_eq!(label.text.as_deref(), Some("Verify"));
            canvas.drain().await?;
            let reopened = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(reopened.document.drawing(), canvas.editor.doc.drawing());
            assert_eq!(reopened.summary.revision.number, 5);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.drawing().label_for(&arrow).is_none());
            assert!(canvas.editor.doc.drawing().label_for(&owner).is_some());
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn dense_path_handles_remain_pickable_at_different_zooms() -> Result<()> {
    use super::canvas_gesture::CanvasGesture;
    use eframe::egui::Shape;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.act(CanvasAction::Path {
                kind: CanvasElementKind::Line,
                points: (0..=200).map(|i| [f64::from(i) - 100., 0.]).collect(),
                bind: false,
                curved: false,
            });
            for zoom in [1., 2.5] {
                let mut viewport = canvas.editor.doc.viewport;
                viewport.zoom = zoom;
                canvas.editor.view(viewport);
                let output = canvas.frame(vec![]);
                let handles: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Circle(c) if c.radius == 4. && canvas.area.contains(c.center) => {
                            Some(c.center)
                        }
                        _ => None,
                    })
                    .collect();
                let origin = canvas.area.center();
                let x = 100. * zoom as f32;
                assert_eq!(handles.first(), Some(&(origin - vec2(x, 0.))));
                assert_eq!(handles.last(), Some(&(origin + vec2(x, 0.))));
                assert!(handles.len() > 5 && handles.len() < 100);
                let p = handles[2];
                let index = (100. + (p.x - origin.x) / zoom as f32).round() as usize;
                canvas.pointer(p, PointerButton::Primary, true);
                let Some(CanvasGesture::Vertex { index: picked, .. }) = canvas.editor.gesture
                else {
                    panic!("Handle at {p:?} was not picked at {zoom}x");
                };
                assert_eq!(index, picked);
                canvas.pointer(p, PointerButton::Primary, false);
            }
            canvas.drain().await?;
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn gestures_commit_once_and_history_survives_the_window() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let primary = PointerButton::Primary;
            let a = pos2(170., 250.);
            let b = a + vec2(150., 85.);
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(a, b, primary);
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 1);
            let rect = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!([rect.width, rect.height], [150., 85.]);
            canvas.drag(a + vec2(25., 15.), a + vec2(45., 40.), primary);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().bounds,
                rect.translated([20., 25.])
            );
            canvas.drag(b + vec2(20., 25.), b + vec2(70., 35.), primary);
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds.width, 200.);
            canvas.key(Key::A, Modifiers::NONE);
            canvas.key(Key::A, Modifiers::NONE);
            for point in [pos2(400., 310.), pos2(475., 190.), pos2(630., 310.)] {
                canvas.click(point);
            }
            canvas.key(Key::Enter, Modifiers::NONE);
            let arrow = canvas.editor.doc.selected().unwrap();
            assert!(arrow.rounded && arrow.points.len() == 3 && arrow.path().len() > 3);
            canvas.drag(pos2(475., 190.), pos2(490., 215.), primary);
            let arrow = canvas.editor.doc.selected().unwrap();
            assert_eq!(
                arrow.points[1],
                canvas.editor.doc.viewport.world([
                    490. - canvas.area.min.x as f64,
                    215. - canvas.area.min.y as f64
                ])
            );
            canvas.key(Key::A, Modifiers::COMMAND);
            assert_eq!(canvas.editor.doc.selection.len(), 2);
            canvas.key(Key::ArrowDown, Modifiers::SHIFT);
            canvas.key(Key::D, Modifiers::COMMAND);
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 4);
            canvas.key(Key::Delete, Modifiers::NONE);
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 2);
            canvas.drain().await?;
            let id = canvas.editor.summary.id;
            assert_eq!(canvas.worker.store.history(id)?.len(), 9);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 4);
            canvas.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
            canvas.drain().await?;
            assert_eq!(
                canvas
                    .worker
                    .store
                    .open(id)?
                    .document
                    .drawing()
                    .elements
                    .len(),
                2
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn pan_zoom_preview_and_paste_focus_are_independent_of_geometry() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::A, Modifiers::NONE);
            canvas.drag(pos2(200., 200.), pos2(460., 200.), PointerButton::Primary);
            assert_eq!(canvas.editor.doc.selected().unwrap().points.len(), 2);
            let start = canvas.editor.doc.viewport;
            canvas.drag(pos2(200., 200.), pos2(350., 240.), PointerButton::Middle);
            assert_eq!(canvas.editor.doc.viewport.center, [-150., -40.]);
            canvas.key(Key::Equals, Modifiers::COMMAND);
            assert!(canvas.editor.doc.viewport.zoom > start.zoom);
            assert_eq!(canvas.worker.ctx.zoom_factor(), 1.);
            canvas.key(Key::Num1, Modifiers::SHIFT);
            let before = canvas.editor.doc.viewport;
            canvas.size = vec2(486., 410.);
            canvas.frame(vec![]);
            assert!(canvas.area.width() <= 486. && canvas.area.height() > 140.);
            let view = canvas.editor.doc.viewport;
            assert_eq!(view.center, before.center);
            let preview = view.preview([108., 80.]);
            assert_eq!(preview.center, before.center);
            let ctx = canvas.worker.ctx.clone();
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let surface = CanvasPainter::new(
                    ui.painter(),
                    Rect::from_min_size(pos2(51., 14.), vec2(108., 80.)),
                    preview,
                );
                assert!(
                    surface
                        .world(surface.pos(before.center))
                        .iter()
                        .zip(before.center)
                        .all(|(a, b)| (*a - b).abs() < 0.001)
                );
            });
            output.textures_delta.clear();
            canvas.editor.focus = true;
            canvas.frame(vec![]);
            canvas.key(Key::V, Modifiers::NONE);
            assert_eq!(canvas.editor.tool, CanvasTool::Select);
            assert!(!canvas.editor.busy);
            canvas.frame(vec![
                Event::Key {
                    key: Key::V,
                    physical_key: Some(Key::V),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                },
                Event::Paste("Fixture text".to_owned()),
            ]);
            assert!(canvas.editor.pastes.is_empty());
            assert_eq!(
                canvas.editor.doc.selected().unwrap().kind,
                CanvasElementKind::Text
            );
            canvas.frame(vec![Event::Key {
                key: Key::V,
                physical_key: Some(Key::V),
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            assert!(!canvas.editor.busy);
            canvas.editor.act(CanvasAction::SelectAll);
            canvas.editor.finish(&canvas.worker);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, 2);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

use super::*;
use crate::canvas::canvas_close::CanvasClose;
use crate::canvas::canvas_dialog::CanvasDialog;
use crate::canvas::canvas_library::CanvasLibrary;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;

#[test]
fn normal_idle_and_minimized_windows_sleep_while_offscreen_command_windows_stay_live() -> Result<()>
{
    use crate::canvas::CanvasView;
    use eframe::egui::ViewportId;
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let head = store.create("Refresh".parse()?, None, CanvasScene::blank()?)?;
    let id = head.summary.id;
    let mut library = CanvasLibrary::new(store);
    library.editors.insert(id, CanvasEditor::new(head));
    let target = CanvasView::Editor.target(id);
    for (background, minimized) in [(false, false), (true, false), (true, true)] {
        let ctx = Context::default();
        let mut delay = Duration::ZERO;
        for _ in 0..5 {
            let mut input = RawInput::default();
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .minimized = Some(minimized);
            let mut output = ctx.run_ui(input, |ui| {
                library.refresh_visible(ui.ctx(), &target, background);
            });
            delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
            output.textures_delta.clear();
        }
        assert!(!library.editors[&id].head.pending());
        if background && !minimized {
            assert!(
                delay > Duration::ZERO && delay <= Duration::from_secs(3),
                "{delay:?}"
            );
        } else {
            assert_eq!(delay, Duration::MAX);
        }
    }
    Ok(())
}

#[tokio::test]
async fn rename_uses_the_real_menu_and_keeps_the_selection_tool_and_next_undo() -> Result<()> {
    fn open_name(canvas: &mut Drawing) {
        let more = canvas.menu_position("More");
        canvas.click(more);
        let rename = canvas.menu_position("Rename drawing");
        canvas.click(rename);
        canvas.frame(Vec::new());
        assert!(matches!(
            canvas.editor.dialog,
            Some(CanvasDialog::Rename { .. })
        ));
        assert!(!canvas.editor.has_draft());
    }

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            canvas.size = vec2(620., 500.);
            canvas.frame(Vec::new());
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(148., 125.), pos2(298., 235.), PointerButton::Primary);
            canvas.drain().await?;
            let before = canvas.editor.summary.clone();
            let selection = canvas.editor.doc.selection.clone();
            assert_eq!(selection.len(), 1);
            canvas.key(Key::D, Modifiers::NONE);
            let tool = canvas.editor.tool;
            assert_eq!(tool, CanvasTool::Draw(CanvasElementKind::Diamond));

            open_name(&mut canvas);
            canvas.frame(vec![Event::Text("Cancelled".into())]);
            assert!(matches!(&canvas.editor.dialog, Some(CanvasDialog::Rename { value }) if value == "Cancelled"));
            assert!(canvas.editor.has_draft());
            canvas.key(Key::Escape, Modifiers::NONE);
            assert!(canvas.editor.dialog.is_none());
            assert!(!canvas.editor.has_draft());
            assert_eq!(canvas.editor.summary.title, before.title);

            open_name(&mut canvas);
            let cancel = canvas.menu_position("Cancel");
            canvas.frame(vec![Event::Text("   ".into())]);
            assert_eq!(canvas.menu_position("Cancel"), cancel);
            let output = canvas.frame(Vec::new());
            assert!(output.shapes.iter().any(|part| matches!(&part.shape,
                eframe::egui::Shape::Text(t)
                    if t.galley.text() == "Give the canvas a name" && part.clip_rect.contains(t.pos)
            )));
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(canvas.editor.dialog.is_some());
            canvas.frame(vec![Event::Text("  Dispatch ✓  ".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(canvas.editor.dialog.is_none());
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.title.as_str(), "Dispatch ✓");
            assert_eq!(canvas.editor.summary.revision, before.revision);
            assert_eq!(canvas.editor.doc.selection, selection);
            assert_eq!(canvas.editor.tool, tool);
            assert_eq!(canvas.worker.store.summary(before.id)?, canvas.editor.summary);
            canvas.frame(Vec::new());
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.elements, 0);
            assert_eq!(canvas.editor.summary.title.as_str(), "Dispatch ✓");
            Ok(())
        })
        .await
}

#[tokio::test]
async fn history_never_drops_an_unfinished_path_or_starts_an_empty_undo() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            drawing.editor.flush_view(&drawing.worker);
            drawing.editor.history_action(CanvasHistoryAction::Undo);
            assert!(!drawing.editor.busy);
            drawing.editor.history_action(CanvasHistoryAction::Redo);
            assert!(!drawing.editor.busy);
            drawing.key(Key::R, Modifiers::NONE);
            drawing.drag(pos2(110., 221.), pos2(254., 360.), PointerButton::Primary);
            drawing.drain().await?;
            drawing.key(Key::A, Modifiers::NONE);
            drawing.click(pos2(367., 252.));
            drawing.click(pos2(507., 362.));
            let path = drawing.editor.path.clone();
            assert_eq!(path.len(), 2);
            drawing.key(Key::Z, Modifiers::COMMAND);
            drawing.key(Key::Y, Modifiers::COMMAND);
            assert!(!drawing.editor.busy);
            assert_eq!(drawing.editor.path, path);
            drawing.editor.paste_from(&drawing.worker, [0., 0.], || {
                Err(eyre::eyre!(
                    "An unfinished path must block clipboard capture"
                ))
            });
            assert!(!drawing.editor.busy);
            assert!(drawing.editor.pastes.is_empty());
            assert!(
                drawing
                    .editor
                    .error
                    .take()
                    .unwrap()
                    .contains("finish a path")
            );
            assert_eq!(drawing.editor.path, path);
            assert_eq!(drawing.editor.summary.revision.number, 1);
            drawing.key(Key::Enter, Modifiers::NONE);
            drawing.drain().await?;
            assert_eq!(drawing.editor.doc.drawing().elements.len(), 2);
            drawing.key(Key::Z, Modifiers::COMMAND);
            drawing.drain().await?;
            assert_eq!(drawing.editor.doc.drawing().elements.len(), 1);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn an_inactive_drawing_saves_its_debounced_view_without_a_close_or_draw() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing {
                mut editor, worker, ..
            } = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            editor.zoom(1.9, Some([334., 100.]));
            let view = editor.doc.viewport;
            let id = editor.summary.id;
            let mut library = CanvasLibrary::new(worker.store.clone());
            library.editors.insert(id, editor);
            library.rows = worker.store.list()?.documents;
            library.inventory = crate::canvas::canvas_refresh::CanvasRefresh::fresh();
            // This is the app-wide poll called even for an unrelated active tab.
            timeout(Duration::from_secs(12), async {
                while library.has_draft() {
                    library.receive(&worker);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await?;
            assert_eq!(worker.store.open(id)?.document.viewport, view);
            assert_eq!(library.rows[0].viewport, view);
            library.refresh_visible(
                &worker.ctx,
                &crate::portal_tab_target::PortalTabTarget::Page(
                    crate::portal_page::PortalPage::Excalidraw,
                ),
                false,
            );
            assert!(!library.inventory.pending());
            worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn close_keeps_late_failures_visible_without_treating_whitespace_as_a_draft() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing {
                mut editor, worker, ..
            } = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            editor.text([500., 30.], false);
            if let Some(CanvasDialog::Text { value, .. }) = &mut editor.dialog {
                value.push_str(" \n ");
            }
            assert!(!editor.has_draft());
            editor.dialog = None;
            let id = editor.summary.id;
            let mut library = CanvasLibrary::new(worker.store.clone());
            let (release, wait) = std::sync::mpsc::sync_channel(1);
            editor.paste_from(&worker, [30., 80.], move || {
                wait.recv_timeout(Duration::from_secs(10))?;
                Err(eyre::eyre!("Image no longer available"))
            });
            editor.finish(&worker);
            library.editors.insert(id, editor);
            assert_eq!(library.prepare_close(&worker), CanvasClose::Saving);
            release.send(())?;
            let state = timeout(Duration::from_secs(12), async {
                loop {
                    let state = library.prepare_close(&worker);
                    if state != CanvasClose::Saving {
                        break state;
                    }
                    tokio::time::sleep(Duration::from_millis(3)).await;
                }
            })
            .await?;
            assert_eq!(state, CanvasClose::Review(id));
            assert!(
                library.editors[&id]
                    .error
                    .as_deref()
                    .unwrap()
                    .contains("Image no longer available")
            );
            // The editor has to render the failure before a second close is allowed.
            let mut output = worker.ctx.run_ui(RawInput::default(), |ui| {
                library.editors.get_mut(&id).unwrap().show_notice(ui);
            });
            output.textures_delta.clear();
            assert!(library.editors[&id].error.is_some());
            assert_eq!(library.prepare_close(&worker), CanvasClose::Ready);
            worker.tracker.finish(&scope).await
        })
        .await
}

async fn drain_tracked_work(worker: &CanvasWorker) -> Result<()> {
    timeout(Duration::from_secs(5), async {
        loop {
            worker.tracker.prune()?;
            if worker.tracker.is_empty()? {
                return eyre::Ok(());
            }
            tokio::task::yield_now().await;
        }
    })
    .await?
}

#[tokio::test(flavor = "current_thread")]
async fn cancelling_a_save_before_first_poll_leaves_a_recoverable_draft() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing {
                worker, mut editor, ..
            } = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let id = editor.summary.id;
            let original = worker.store.open(id)?;
            editor.act(CanvasAction::Text {
                at: [1., 2.],
                text: "Keep my edit".into(),
            });
            editor.finish(&worker);
            assert!(editor.pending_save());
            let tasks = worker.tracker.active_work()?;
            let save = tasks
                .iter()
                .find(|row| row.description == "Saving canvas")
                .unwrap();
            // A current-thread runtime guarantees the worker has not started.
            assert!(worker.tracker.cancel(save.work_id, "Stop before polling")?);
            drain_tracked_work(&worker).await?;
            let mut library = CanvasLibrary::new(worker.store.clone());
            library.editors.insert(id, editor);
            assert_eq!(library.prepare_close(&worker), CanvasClose::Review(id));
            let editor = &library.editors[&id];
            assert!(!editor.pending_save());
            assert!(editor.conflict.is_some());
            assert!(editor.has_draft());
            assert_eq!(original.summary, worker.store.open(id)?.summary);
            let recovered = worker.store.save_copy("Recovered".parse()?, &editor.doc)?;
            assert_eq!(recovered.document.drawing().elements.len(), 1);
            assert_eq!(
                recovered.document.drawing().elements[0].text.as_deref(),
                Some("Keep my edit")
            );
            assert_eq!(original.summary, worker.store.open(id)?.summary);
            worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test(flavor = "current_thread")]
async fn cancelling_while_waiting_for_image_preparation_releases_the_queue() -> Result<()> {
    use crate::canvas::canvas_change::CanvasChange;
    use cloud_terrastodon_excalidraw::CanvasRaster;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            drawing.editor.flush_view(&drawing.worker);
            drawing.drain().await?;
            let (prepared, wait) = tokio::sync::oneshot::channel();
            drawing.editor.special(CanvasChange::Paste(wait));
            drawing.editor.finish(&drawing.worker);
            tokio::task::yield_now().await;
            let tasks = drawing.worker.tracker.active_work()?;
            let save = tasks
                .iter()
                .find(|row| row.description == "Saving canvas")
                .unwrap();
            assert!(
                drawing
                    .worker
                    .tracker
                    .cancel(save.work_id, "Stop waiting on the image")?
            );
            drain_tracked_work(&drawing.worker).await?;
            assert!(prepared.is_closed());
            drawing.editor.poll(&mut drawing.textures);
            assert!(!drawing.editor.pending_save());
            assert!(drawing.editor.conflict.is_none());
            assert!(drawing.editor.error.take().unwrap().contains("stopped"));
            assert!(drawing.editor.doc.drawing().elements.is_empty());
            drawing.editor.paste_from(&drawing.worker, [0., 0.], || {
                CanvasRaster::from_rgba(2, 2, [255, 255, 0, 255].repeat(4))
            });
            drawing.editor.finish(&drawing.worker);
            drawing.drain().await?;
            assert_eq!(drawing.editor.summary.elements, 1);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn cancelling_during_cut_completes_the_cut_without_starting_the_next_change() -> Result<()> {
    use crate::canvas::canvas_change::CanvasChange;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            drawing.editor.act(CanvasAction::Text {
                at: [50., 50.],
                text: "Cut this".into(),
            });
            let (ready, wait) = tokio::sync::oneshot::channel();
            let (resume, block) = std::sync::mpsc::sync_channel(1);
            drawing.editor.special(CanvasChange::CopySelection {
                cut: true,
                deliver: Box::new(move |text| {
                    assert!(text.contains("Cut this"));
                    ready.send(()).unwrap();
                    block.recv_timeout(Duration::from_secs(8))?;
                    Ok(())
                }),
            });
            drawing.editor.special(CanvasChange::PasteSelection(
                "Do not paste".into(),
                [7., 8.],
            ));
            drawing.editor.finish(&drawing.worker);
            timeout(Duration::from_secs(5), wait).await??;
            let tasks = drawing.worker.tracker.active_work()?;
            let save = tasks
                .iter()
                .find(|row| row.description == "Saving canvas")
                .unwrap();
            assert!(
                drawing
                    .worker
                    .tracker
                    .cancel(save.work_id, "Stop after the cut")?
            );
            resume.send(())?;
            drain_tracked_work(&drawing.worker).await?;
            drawing.editor.poll(&mut drawing.textures);
            assert!(!drawing.editor.pending_save());
            assert!(drawing.editor.conflict.is_none());
            assert!(drawing.editor.error.take().unwrap().contains("stopped"));
            assert_eq!(drawing.editor.summary.revision.number, 2);
            assert!(drawing.editor.doc.drawing().elements.is_empty());
            let stored = drawing.worker.store.open(drawing.editor.summary.id)?;
            assert_eq!(stored.summary, drawing.editor.summary);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test(flavor = "current_thread")]
async fn a_pending_save_wakes_on_worker_updates_without_a_polling_timer() -> Result<()> {
    use eframe::egui::ViewportId;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            drawing.editor.act(CanvasAction::Text {
                at: [0., 0.],
                text: "Wait".into(),
            });
            drawing.editor.finish(&drawing.worker);
            let ctx = drawing.worker.ctx.clone();
            let mut delay = Duration::ZERO;
            for _ in 0..5 {
                let mut output = ctx.run_ui(RawInput::default(), |_| {
                    drawing.editor.poll(&mut drawing.textures);
                });
                delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
                output.textures_delta.clear();
            }
            assert!(drawing.editor.saving);
            assert_eq!(delay, Duration::MAX);
            drain_tracked_work(&drawing.worker).await?;
            assert!(ctx.has_requested_repaint_for(&ViewportId::ROOT));
            drawing.drain().await?;
            assert_eq!(drawing.editor.summary.elements, 1);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test(flavor = "current_thread")]
async fn polling_before_submission_keeps_each_paste_with_its_own_preview() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasRaster;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let worker = &drawing.worker;
            let editor = &mut drawing.editor;
            editor.paste_from(worker, [10., 15.], || {
                CanvasRaster::from_rgba(2, 2, [240, 0, 0, 255].repeat(4))
            });
            editor.finish(worker);
            editor.paste_from(worker, [35., 40.], || {
                CanvasRaster::from_rgba(2, 2, [0, 100, 0, 255].repeat(4))
            });
            // The close path and split-pane poll may run before the second
            // paste has entered the ordered writer.
            editor.poll(&mut drawing.textures);
            assert_eq!(editor.pastes.len(), 2);
            drain_tracked_work(worker).await?;
            editor.poll(&mut drawing.textures);
            assert_eq!(editor.summary.elements, 1);
            assert!(editor.busy);
            assert_eq!(editor.pastes.len(), 1);
            editor.finish(worker);
            drawing.drain().await?;
            assert!(drawing.editor.pastes.is_empty());
            let elements = &drawing.editor.doc.drawing().elements;
            assert_eq!(elements[0].bounds.center(), [10., 15.]);
            assert_eq!(elements[1].bounds.center(), [35., 40.]);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn shutdown_owns_a_cancelled_blocking_job_until_its_last_result() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing { worker, .. } =
                Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let (ready, wait) = tokio::sync::oneshot::channel();
            let (resume, block) = std::sync::mpsc::sync_channel(1);
            let (observed, cancelled) = tokio::sync::oneshot::channel();
            let result = worker.launch::<()>("Synthetic blocked transfer", move |_, job| {
                ready.send(()).unwrap();
                block.recv_timeout(Duration::from_secs(8))?;
                observed.send(job.is_cancelled()).unwrap();
                Err(eyre::eyre!("Failure while draining the blocked transfer"))
            })?;
            timeout(Duration::from_secs(5), wait).await??;
            drop(result);
            let drain = worker.tracker.finish(&scope);
            tokio::pin!(drain);
            let early = timeout(Duration::from_millis(80), &mut drain).await;
            resume.send(())?;
            assert!(
                early.is_err(),
                "The blocking worker was detached: {early:?}"
            );
            assert!(timeout(Duration::from_secs(5), cancelled).await??);
            let error = timeout(Duration::from_secs(5), drain).await?.unwrap_err();
            assert!(format!("{error:#}").contains("Failure while draining the blocked transfer"));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn failed_image_capture_after_editor_drop_reaches_the_work_tracker() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing {
                mut editor, worker, ..
            } = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let (ready, wait) = tokio::sync::oneshot::channel();
            let (resume, block) = std::sync::mpsc::sync_channel(1);
            editor.paste_from(&worker, [0., 0.], move || {
                ready.send(()).unwrap();
                block.recv_timeout(Duration::from_secs(8))?;
                Err(eyre::eyre!("Synthetic capture failed after close"))
            });
            timeout(Duration::from_secs(5), wait).await??;
            drop(editor);
            resume.send(())?;
            drain_tracked_work(&worker).await?;
            let error = worker.tracker.finish(&scope).await.unwrap_err();
            assert!(format!("{error:#}").contains("Synthetic capture failed after close"));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn failure_after_the_canvas_receiver_is_dropped_reaches_the_tracker() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing { worker, .. } =
                Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let (ready, wait) = tokio::sync::oneshot::channel();
            let (resume, block) = std::sync::mpsc::sync_channel(1);
            let result = worker.launch::<()>("Synthetic dropped result", move |_, _| {
                ready.send(()).unwrap();
                block.recv_timeout(Duration::from_secs(8))?;
                Err(eyre::eyre!("Fixture failure with no receiver"))
            })?;
            timeout(Duration::from_secs(5), wait).await??;
            drop(result);
            resume.send(())?;
            drain_tracked_work(&worker).await?;
            let error = worker.tracker.finish(&scope).await.unwrap_err();
            assert!(format!("{error:#}").contains("Fixture failure with no receiver"));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn cancelling_one_import_before_publication_keeps_the_window_available_for_retry()
-> Result<()> {
    use crate::canvas::canvas_result::CanvasResult;
    use tokio::sync::oneshot;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing { worker, .. } =
                Drawing::new(&scope, CanvasStore::new(dir.path().join("library")))?;
            let mut library = CanvasLibrary::new(worker.store.clone());
            let path = dir.path().join("retry.excalidraw");
            let source = CanvasScene::blank()?.excalidraw_json(&worker.store.assets())?;
            std::fs::write(&path, &source)?;
            let (ready, wait) = oneshot::channel();
            let (resume, block) = std::sync::mpsc::sync_channel(1);
            let file = path.clone();
            library.submit_scoped(&worker, "Import test drawing", move |store, job| {
                ready.send(()).unwrap();
                block.recv_timeout(Duration::from_secs(8))?;
                let opened = store.import_scoped(&file, job)?;
                Ok(CanvasResult::Opened(Box::new(opened)))
            });
            timeout(Duration::from_secs(5), wait).await??;
            let tasks = worker.tracker.active_work()?;
            let import = tasks
                .iter()
                .find(|row| row.description == "Import test drawing")
                .unwrap();
            assert!(
                worker
                    .tracker
                    .cancel(import.work_id, "Stop one canvas import")?
            );
            resume.send(())?;
            timeout(Duration::from_secs(8), async {
                while library.job.is_some() {
                    assert!(library.receive(&worker).is_none());
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(library.error.is_some());
            assert!(!scope.is_cancelled());
            assert_eq!(worker.store.list()?.documents.len(), 1);
            assert_eq!(std::fs::read_to_string(&path)?, source);
            library.import(&worker, path, false);
            let opened = timeout(Duration::from_secs(8), async {
                loop {
                    if let Some(id) = library.receive(&worker) {
                        break id;
                    }
                    assert!(library.job.is_some(), "{:?}", library.error);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert_eq!(worker.store.open(opened)?.summary.title.as_str(), "retry");
            assert_eq!(worker.store.list()?.documents.len(), 2);
            worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn closing_after_a_failed_library_operation_waits_for_the_error_to_be_shown() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let Drawing { worker, .. } =
                Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let mut library = CanvasLibrary::new(worker.store.clone());
            library.submit(&worker, "Synthetic failed export", |_| {
                Err(eyre::eyre!("Destination already exists"))
            });
            assert_eq!(library.prepare_close(&worker), CanvasClose::Saving);
            let mut output = worker.ctx.run_ui(RawInput::default(), |ui| {
                let before = ui.available_rect_before_wrap();
                library.feedback(ui);
                assert_eq!(before, ui.available_rect_before_wrap());
            });
            output.textures_delta.clear();
            timeout(Duration::from_secs(8), async {
                while library.job.is_some() {
                    library.receive(&worker);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert_eq!(library.prepare_close(&worker), CanvasClose::ReviewLibrary);
            assert!(library.has_draft());
            let mut output = worker.ctx.run_ui(RawInput::default(), |ui| {
                library.feedback(ui);
            });
            output.textures_delta.clear();
            assert!(library.error.as_deref().unwrap().contains("already exists"));
            assert_eq!(library.prepare_close(&worker), CanvasClose::Ready);
            worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test(flavor = "current_thread")]
async fn cancelled_capture_releases_the_next_pending_paste() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasRaster;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let worker = &drawing.worker;
            let editor = &mut drawing.editor;
            editor.paste_from(worker, [1., 2.], || panic!("Cancelled before capture"));
            let tasks = worker.tracker.active_work()?;
            let first = tasks
                .iter()
                .find(|row| row.description == "Preparing canvas image")
                .unwrap();
            editor.paste_from(worker, [3., 4.], || {
                CanvasRaster::from_rgba(2, 1, [44, 55, 66, 255].repeat(2))
            });
            editor.finish(worker);
            assert!(
                worker
                    .tracker
                    .cancel(first.work_id, "Skip the first capture")?
            );
            drain_tracked_work(worker).await?;
            editor.poll(&mut drawing.textures);
            assert!(!editor.busy);
            assert!(!editor.saving);
            assert!(editor.pastes.is_empty());
            assert!(
                editor
                    .error
                    .take()
                    .unwrap()
                    .contains("Image processing stopped")
            );
            assert_eq!(editor.summary.elements, 1);
            assert_eq!(editor.doc.selected().unwrap().bounds.center(), [3., 4.]);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn pending_images_allow_fit_and_text_paste_then_drain_rapid_undo_redo() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasRaster;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            drawing.key(Key::R, Modifiers::NONE);
            drawing.drag(pos2(115., 240.), pos2(340., 360.), PointerButton::Primary);
            drawing.drain().await?;
            let (release, wait) = std::sync::mpsc::sync_channel(1);
            drawing
                .editor
                .paste_from(&drawing.worker, [10., 20.], move || {
                    wait.recv_timeout(Duration::from_secs(8))?;
                    CanvasRaster::from_rgba(8, 8, [255, 255, 0, 255].repeat(64))
                });
            drawing.frame(vec![]);
            drawing.editor.zoom(3., None);
            drawing.key(Key::Num1, Modifiers::SHIFT);
            assert!(drawing.editor.busy);
            assert_eq!(drawing.editor.doc.viewport.zoom, 1.);
            let view = drawing.editor.doc.viewport;
            drawing.frame(vec![Event::Paste("Queued note".into())]);
            release.send(())?;
            drawing.drain().await?;
            assert_eq!(drawing.editor.doc.viewport, view);
            assert_eq!(drawing.editor.summary.revision.number, 3);
            assert_eq!(
                drawing.editor.doc.selected().unwrap().text.as_deref(),
                Some("Queued note")
            );
            for _ in 0..5 {
                drawing.editor.history_action(CanvasHistoryAction::Undo);
            }
            drawing.frame(vec![]);
            drawing.drain().await?;
            assert_eq!(drawing.editor.summary.revision.number, 6);
            assert!(drawing.editor.doc.drawing().elements.is_empty());
            for _ in 0..5 {
                drawing.editor.history_action(CanvasHistoryAction::Redo);
            }
            drawing.frame(vec![]);
            drawing.drain().await?;
            assert_eq!(drawing.editor.summary.revision.number, 9);
            assert_eq!(drawing.editor.doc.drawing().elements.len(), 3);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

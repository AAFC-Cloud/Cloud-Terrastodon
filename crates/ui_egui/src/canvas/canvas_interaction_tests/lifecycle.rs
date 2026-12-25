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
    let head = store.create("Refresh".into(), None, CanvasScene::blank()?)?;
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
            assert_eq!(worker.store.open(opened)?.summary.title, "retry");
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

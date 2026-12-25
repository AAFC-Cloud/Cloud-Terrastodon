use super::*;
use crate::canvas::canvas_change::CanvasChange;
use crate::canvas::canvas_dialog::CanvasDialog;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasRaster;
use std::sync::mpsc;

async fn finish_writes(drawing: &mut Drawing) -> Result<()> {
    drawing.editor.finish(&drawing.worker);
    timeout(Duration::from_secs(10), async {
        while drawing.editor.saving {
            drawing
                .editor
                .poll(&drawing.worker.ctx, &mut drawing.textures);
            tokio::task::yield_now().await;
        }
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn stale_commands_offer_recovery_and_never_run_later_transfers() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            for operation in ["undo", "cut", "paste", "text", "icon"] {
                let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
                let id = drawing.editor.summary.id;
                drawing.editor.act(CanvasAction::Text {
                    at: [0., 0.],
                    text: "Keep me".into(),
                });
                drawing.editor.finish(&drawing.worker);
                drawing.drain().await?;
                let store = drawing.worker.store.clone();
                let prior = store.open(id)?;
                let external = store.apply(&prior, &[CanvasAction::Move { delta: [55., 66.] }])?;
                let editor = &mut drawing.editor;
                let at = [126., 49.];
                let (delivered, delivery) = mpsc::sync_channel(1);
                match operation {
                    "undo" => editor.history_action(CanvasHistoryAction::Undo),
                    "cut" => editor.special(CanvasChange::CopySelection {
                        cut: true,
                        deliver: Box::new(move |text| {
                            delivered
                                .send(text)
                                .map_err(|_| eyre::eyre!("Closed selection channel"))
                        }),
                    }),
                    "paste" => editor.paste_from(&drawing.worker, at, || {
                        CanvasRaster::from_rgba(8, 8, [221, 90, 88, 255].repeat(64))
                    }),
                    "text" => editor.special(CanvasChange::PasteSelection("Pasted".into(), at)),
                    "icon" => {
                        let icon = CanvasIcon::search("strg acct")?.remove(0);
                        editor.special(CanvasChange::Icon(icon.key, at));
                    }
                    _ => unreachable!(),
                }
                let (send, receive) = mpsc::sync_channel(1);
                editor.special(CanvasChange::CopySelection {
                    cut: false,
                    deliver: Box::new(move |_| {
                        send.send(())
                            .map_err(|_| eyre::eyre!("Closed test clipboard"))
                    }),
                });
                finish_writes(&mut drawing).await?;
                let editor = &drawing.editor;
                let conflict = editor.conflict.as_deref().unwrap_or_default();
                assert!(
                    conflict.contains("another editor"),
                    "{operation}: {conflict}"
                );
                assert!(conflict.contains("Stopped 1"), "{operation}: {conflict}");
                assert!(receive.try_recv().is_err());
                assert!(editor.error.is_none());
                assert!(editor.has_draft());
                assert!(!editor.busy);
                assert!(editor.pastes.is_empty());
                let count = match operation {
                    "undo" => 1,
                    "cut" => {
                        assert!(delivery.try_recv()?.contains("Keep me"));
                        0
                    }
                    _ => 2,
                };
                let copy = store.save_copy("Recovered".into(), &editor.doc)?;
                let reopened = store.open(copy.summary.id)?;
                assert_eq!(reopened.summary.elements, count, "{operation}");
                assert_eq!(reopened.document.drawing(), editor.doc.drawing());
                assert_eq!(store.summary(id)?, external.summary);
                drawing.worker.tracker.finish(&scope).await?;
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_batch_reports_every_failed_input_and_still_saves_the_valid_file() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            let image = dir.path().join("good.png");
            let pixels = CanvasRaster::from_rgba(8, 8, [23, 90, 127, 255].repeat(64))?;
            std::fs::write(&image, pixels.png()?)?;
            drawing.editor.image_files(
                &drawing.worker,
                [0., 0.],
                vec![
                    dir.path().join("first-missing.png"),
                    dir.path().join("second-missing.jpg"),
                    image,
                ],
            );
            assert!(!drawing.editor.can_history(CanvasHistoryAction::Redo));
            assert!(drawing.editor.can_history(CanvasHistoryAction::Undo));
            finish_writes(&mut drawing).await?;
            let editor = &drawing.editor;
            assert!(editor.conflict.is_none());
            let error = editor.error.as_deref().unwrap();
            assert!(
                error.contains("first-missing.png") && error.contains("second-missing.jpg"),
                "{error}"
            );
            assert_eq!(editor.summary.elements, 1);
            assert_eq!(editor.summary.revision.number, 1);
            assert!(editor.has_draft());
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn copying_leaves_focus_alone_and_a_completed_insert_respects_a_new_dialog() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let mut drawing = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            drawing.editor.act(CanvasAction::Text {
                at: [50., 50.],
                text: "Original".into(),
            });
            drawing.editor.focus = false;
            drawing.editor.special(CanvasChange::CopySelection {
                cut: false,
                deliver: Box::new(|text| {
                    assert!(text.contains("Original"));
                    Ok(())
                }),
            });
            finish_writes(&mut drawing).await?;
            assert!(!drawing.editor.focus);
            assert_eq!(drawing.editor.summary.revision.number, 1);
            drawing.editor.paste_from(&drawing.worker, [0., 0.], || {
                CanvasRaster::from_rgba(2, 2, vec![201; 16])
            });
            assert!(drawing.editor.busy);
            assert!(!drawing.editor.ready_to_copy());
            assert!(drawing.editor.error.take().unwrap().contains("copy or cut"));
            drawing.editor.icons([10., 20.]);
            drawing.editor.focus = false;
            finish_writes(&mut drawing).await?;
            assert!(!drawing.editor.focus);
            assert!(matches!(
                &drawing.editor.dialog,
                Some(CanvasDialog::Icons { .. })
            ));
            assert_eq!(drawing.editor.summary.revision.number, 2);
            drawing.worker.tracker.finish(&scope).await
        })
        .await
}

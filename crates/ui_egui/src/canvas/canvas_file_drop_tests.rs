use super::CanvasLibrary;
use super::canvas_editor::CanvasEditor;
use super::canvas_textures::CanvasTextures;
use super::canvas_worker::CanvasWorker;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasScene;
use cloud_terrastodon_excalidraw::CanvasStore;
use eframe::egui::Context;
use eframe::egui::DroppedFile;
use eframe::egui::DroppedFileHandle;
use eframe::egui::Event;
use eframe::egui::HoveredFile;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::pos2;
use eframe::egui::vec2;
use eyre::Result;
use image::Rgb;
use image::RgbImage;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use tokio::time::timeout;

#[derive(Debug)]
struct LocalFile(PathBuf);

impl DroppedFile for LocalFile {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn drop_at(at: Pos2, files: &[&Path]) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(860., 540.))),
        events: vec![Event::PointerMoved(at)],
        hovered_files: files
            .iter()
            .map(|path| HoveredFile {
                path: Some(path.to_path_buf()),
                ..Default::default()
            })
            .collect(),
        dropped_files: files
            .iter()
            .map(|path| Arc::new(LocalFile(path.to_path_buf())) as DroppedFileHandle)
            .collect(),
        ..Default::default()
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../excalidraw/tests/fixtures/excalidraw")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_drops_are_pane_local_and_keep_originals_in_input_order() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let store = CanvasStore::new(dir.path().join("library"));
            let worker = CanvasWorker {
                ctx: Context::default(),
                store: store.clone(),
                tracker: AppWorkTracker::new(),
                scope: scope.clone(),
            };
            let path = dir.path().join("synthetic.JPG");
            RgbImage::from_pixel(1024, 640, Rgb([93, 41, 125])).save(&path)?;
            let bytes = fs::read(&path)?;
            let other = fixtures().join("smiley_embedded_v2.png");
            let base = store.create("Drops".into(), None, CanvasScene::blank()?)?;
            let id = base.summary.id;
            let mut editor = CanvasEditor::new(base);
            let mut textures = CanvasTextures::default();
            let mut draw = |editor: &mut CanvasEditor, input: RawInput, expected: usize| {
                let mut output = worker.ctx.run_ui(input, |ui| {
                    editor.draw(ui, &worker, &mut textures, true);
                    textures.finish_pass(ui.ctx(), &worker.store.assets());
                    ui.input(|i| {
                        assert_eq!(i.raw.dropped_files.len(), expected);
                        assert_eq!(i.raw.hovered_files.len(), expected);
                    });
                });
                output.textures_delta.clear();
            };
            // Dragging above the drawing stays available to the shell.
            draw(&mut editor, drop_at(pos2(2., 2.), &[&path]), 1);
            assert!(!editor.busy);
            let inside = pos2(840., 390.);
            draw(
                &mut editor,
                drop_at(inside, &[&path, &other.with_extension("svg")]),
                0,
            );
            assert!(editor.error.take().is_some());
            assert!(!editor.busy);
            draw(&mut editor, drop_at(inside, &[&path, &other]), 0);
            let view = editor.doc.viewport;
            editor.zoom(2., None);
            timeout(Duration::from_secs(10), async {
                while editor.saving {
                    editor.poll(&worker.ctx, &mut textures);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(editor.error.is_none(), "{:?}", editor.error);
            assert_eq!(editor.doc.viewport.zoom, 2. * view.zoom);
            let current = store.open(id)?;
            let items = &current.document.drawing().elements;
            assert_eq!(items.len(), 2);
            assert!(!items[0].bounds.intersects(items[1].bounds));
            for (item, original) in items.iter().zip([bytes, fs::read(&other)?]) {
                assert_eq!(item.kind, CanvasElementKind::Image);
                assert!(view.bounds().contains([item.bounds.x, item.bounds.y]));
                assert!(view.bounds().contains(item.bounds.end()));
                let key = current
                    .document
                    .scene()
                    .asset(item.file_id.as_deref().unwrap())
                    .unwrap()
                    .digest()
                    .unwrap();
                assert_eq!(store.assets().read(key)?, original);
            }
            let prev = store.change_history(&current, CanvasHistoryAction::Undo)?;
            assert_eq!(prev.document.drawing().elements, items[..1]);
            worker.tracker.finish(&scope).await?;
            Ok(())
        })
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropping_a_folder_only_fills_the_field_and_overview_requires_a_real_scene() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let store = CanvasStore::new(dir.path().join("library"));
            let worker = CanvasWorker {
                ctx: Context::default(),
                store: store.clone(),
                tracker: AppWorkTracker::new(),
                scope: scope.clone(),
            };
            let mut library = CanvasLibrary::new(store.clone());
            let at = pos2(400., 140.);
            let drop_into = |library: &mut CanvasLibrary, path: &Path, folder| {
                let mut output = worker.ctx.run_ui(drop_at(at, &[path]), |ui| {
                    if folder {
                        library.folders_ui(ui, &worker);
                    } else {
                        library.overview(ui, &worker);
                    }
                    assert!(ui.input(|i| i.raw.dropped_files.is_empty()));
                });
                output.textures_delta.clear();
            };
            drop_into(&mut library, dir.path(), true);
            assert_eq!(Path::new(&library.folder_path), dir.path());
            assert!(store.folders()?.is_empty());
            assert!(library.job.is_none() && library.scanning.is_none());
            let wait = async |library: &mut CanvasLibrary| -> Result<Option<CanvasId>> {
                Ok(timeout(Duration::from_secs(8), async {
                    loop {
                        let opened = library.receive(&worker);
                        if library.job.is_none() {
                            break opened;
                        }
                        tokio::task::yield_now().await;
                    }
                })
                .await?)
            };
            drop_into(&mut library, &fixtures().join("smiley.png"), false);
            assert!(wait(&mut library).await?.is_none());
            assert!(
                library
                    .error
                    .as_deref()
                    .unwrap()
                    .contains("does not contain")
            );
            assert!(store.list()?.documents.is_empty());
            drop_into(
                &mut library,
                &fixtures().join("smiley_embedded_v2.png"),
                false,
            );
            let id = wait(&mut library).await?.unwrap();
            assert!(store.open(id)?.summary.elements > 0);
            assert_eq!(store.list()?.documents.len(), 1);
            worker.tracker.finish(&scope).await?;
            Ok(())
        })
        .await
}

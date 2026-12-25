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
use image::Rgba;
use image::RgbaImage;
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
            editor.conflict = Some("Concurrent edit".into());
            draw(&mut editor, drop_at(inside, &[&path]), 0);
            assert!(editor.error.take().unwrap().contains("save conflict"));
            assert!(!editor.busy && editor.pastes.is_empty());
            editor.conflict = None;
            editor.path.push([10., 5.]);
            draw(&mut editor, drop_at(inside, &[&path]), 0);
            assert!(editor.error.take().unwrap().contains("finish the path"));
            assert_eq!(editor.path.pop(), Some([10., 5.]));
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mixed_formats_land_inside_the_receiving_pane_without_replacing_the_active_camera()
-> Result<()> {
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
            let mut files = Vec::new();
            for ext in ["GIF", "webp", "bmp", "ico"] {
                let path = dir.path().join(format!("sample.{ext}"));
                // A PNG-based ICO must contain a 32-bit RGBA image.
                RgbaImage::from_pixel(64, 64, Rgba([35, 62, 192, 255])).save(&path)?;
                files.push(path);
            }
            let mut editor =
                CanvasEditor::new(store.create("Split".into(), None, CanvasScene::blank()?)?);
            editor.focus = false;
            let mut active = editor.doc.viewport;
            active.size = [2060., 1240.];
            active.center = [55., 66.];
            editor.view(active);
            let mut textures = CanvasTextures::default();
            let input = drop_at(
                pos2(815., 330.),
                &files.iter().map(|p| p.as_path()).collect::<Vec<_>>(),
            );
            let mut receiver = active;
            let mut output = worker.ctx.run_ui(input, |ui| {
                let area = editor.draw(ui, &worker, &mut textures, false);
                receiver.size = [f64::from(area.width()), f64::from(area.height())];
                textures.finish_pass(ui.ctx(), &worker.store.assets());
            });
            output.textures_delta.clear();
            assert_eq!(editor.doc.viewport, active);
            assert!(editor.saving);
            assert!(!editor.focus);
            timeout(Duration::from_secs(8), async {
                while editor.saving {
                    editor.poll(&worker.ctx, &mut textures);
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert!(editor.error.is_none(), "{:?}", editor.error);
            assert_eq!(editor.doc.viewport, active);
            let current = store.open(editor.summary.id)?;
            let items = &current.document.drawing().elements;
            assert_eq!(items.len(), files.len());
            for (item, path) in items.iter().zip(&files) {
                let asset = current
                    .document
                    .scene()
                    .asset(item.file_id.as_ref().unwrap())
                    .unwrap();
                assert_eq!(
                    store.assets().read(asset.digest().unwrap())?,
                    fs::read(path)?
                );
                assert!(receiver.bounds().contains([item.bounds.x, item.bounds.y]));
                assert!(receiver.bounds().contains(item.bounds.end()));
            }
            worker.tracker.finish(&scope).await
        })
        .await
}

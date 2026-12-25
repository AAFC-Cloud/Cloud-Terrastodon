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
        self.time += 0.075;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let ctx = &self.worker.ctx;
        AgentChatAttachment::note_paste_shortcut(ctx, &raw);
        self.editor.poll(ctx);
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
                self.editor.poll(&self.worker.ctx);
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
            canvas.frame(vec![Event::Paste("Fixture text".to_owned())]);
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

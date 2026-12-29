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
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasScene;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_ui_shell::portal_typography::sync_theme_fonts;
use cloud_terrastodon_ui_shell::shell_theme_typography::ShellThemeTypography;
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

mod alignment;
mod bends;
mod branches;
mod burst_grid;
mod cropping;
mod find;
mod groups;
mod images;
mod json_canvas;
mod library;
mod lifecycle;
mod recovery;
mod references;
mod resizing;
mod shortcuts;
mod split;
mod styles;

struct Drawing {
    editor: CanvasEditor,
    worker: CanvasWorker,
    textures: CanvasTextures,
    typography: Option<ShellThemeTypography>,
    size: Vec2,
    area: Rect,
    time: f64,
}

impl Drawing {
    const MAX_TEXTURE_SIDE: usize = 4096;

    fn new(scope: &CancellationScope, store: CanvasStore) -> Result<Self> {
        let snapshot = store.create("Headless".parse()?, None, CanvasScene::blank()?)?;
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
            typography: None,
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
            // Keep the same device limit for setup and measured frames.
            // Changing it mid-run makes egui recreate its font atlas.
            max_texture_side: Some(Self::MAX_TEXTURE_SIDE),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let ctx = &self.worker.ctx;
        AgentChatAttachment::note_paste_shortcut(ctx, &raw);
        self.editor.poll(&mut self.textures);
        let mut output = ctx.run_ui(raw, |ui| {
            if let Some(typography) = &self.typography {
                sync_theme_fonts(ui, typography);
            }
            self.area = self.editor.draw(ui, &self.worker, &mut self.textures, true);
            self.textures.finish_pass(ctx, &self.worker.store.assets());
        });
        output.textures_delta.clear();
        output
    }

    /// Run the normal input hooks without publishing clipboard writes or
    /// reading the desktop. Call finish explicitly to save an intended edit.
    fn clipboard_frame(
        &mut self,
        events: Vec<Event>,
        mut fallback: impl FnMut(&mut CanvasEditor, &CanvasWorker, [f64; 2]),
    ) {
        use eframe::egui::Sense;
        let ctx = &self.worker.ctx;
        let id = ctx.memory(|m| m.focused()).unwrap();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        AgentChatAttachment::note_paste_shortcut(ctx, &input);
        let mut output = ctx.run_ui(input, |ui| {
            let response = ui.interact(self.area, id, Sense::click_and_drag());
            let surface = CanvasPainter::new(id, ui.painter(), self.area, self.editor.doc.viewport);
            self.editor
                .keys_with_fallback(ui, &response, &surface, &self.worker, &mut fallback);
            assert!(!AgentChatAttachment::take_paste_shortcut(ui, id));
        });
        output.textures_delta.clear();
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
        self.pointer_with(pos, button, pressed, Modifiers::NONE);
    }

    fn pointer_with(
        &mut self,
        pos: Pos2,
        button: PointerButton,
        pressed: bool,
        modifiers: Modifiers,
    ) {
        self.frame_with(
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                },
            ],
            modifiers,
        );
    }

    fn menu_position(&mut self, prefix: &str) -> Pos2 {
        self.frame(Vec::new());
        let output = self.frame(Vec::new());
        output
            .shapes
            .iter()
            .find_map(|part| {
                if let eframe::egui::Shape::Text(t) = &part.shape
                    && t.galley.text().starts_with(prefix)
                {
                    let pos = t.pos + t.galley.size() / 2.;
                    return part.clip_rect.contains(pos).then_some(pos);
                }
                None
            })
            .unwrap_or_else(|| panic!("Missing menu button {prefix}"))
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
                self.editor.poll(&mut self.textures);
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
#[ignore = "Real editor queue and headless frames while preparing a burst of 4K images."]
async fn burst_pastes_keep_the_surface_interactive() -> Result<()> {
    use super::canvas_benchmark::screenshot;

    CancellationToken::new()
        .with_async_scope(async |scope| run_image_burst(&scope, screenshot).await)
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Sustained editor input while saving full-color 4K dashboards."]
async fn full_color_burst_keeps_the_surface_interactive() -> Result<()> {
    use super::canvas_benchmark::full_color_screenshot;

    drop(full_color_screenshot(0)?); // Prepare the reusable heat map before timing.
    CancellationToken::new()
        .with_async_scope(async |scope| run_image_burst(&scope, full_color_screenshot).await)
        .await
}

async fn run_image_burst(
    scope: &CancellationScope,
    screenshot: fn(usize) -> Result<CanvasRaster>,
) -> Result<()> {
    use super::canvas_benchmark::percentile;
    use super::canvas_benchmark::upload_bytes;
    use burst_grid::BurstGrid;
    use cloud_terrastodon_excalidraw::CanvasHistoryAction;
    use std::collections::HashSet;
    use std::env;
    use std::env::VarError;
    use std::time::Instant;

    let temp = tempfile::tempdir()?;
    let mut canvas = Drawing::new(scope, CanvasStore::new(temp.path().to_owned()))?;
    let count = match env::var("CT_CANVAS_BURST_COUNT") {
        Ok(count) => count.parse::<usize>()?,
        Err(VarError::NotPresent) => 12,
        Err(e) => return Err(e.into()),
    };
    eyre::ensure!(count > 0, "Expected a positive image count");
    let individual = match env::var("CT_CANVAS_BURST_INDIVIDUAL") {
        Ok(value) => value.parse::<bool>()?,
        Err(VarError::NotPresent) => false,
        Err(e) => return Err(e.into()),
    };
    if individual {
        canvas.textures = CanvasTextures::individual();
    }
    let shared = u8::from(!individual);
    let mut grid = BurstGrid::new(count);
    let zoom = grid.zoom();
    let mut peak_allocated = 0;
    let mut peak_meshes = 0;
    let mut half_visible = None;
    let mut all_visible = None;
    let mut first_saved = None;
    let deadline = Duration::from_secs((count as u64).saturating_mul(10).max(120));
    let mut peak_resident = 0;
    let mut half = None;
    let mut durable = None;
    let clock = Instant::now();
    let mut samples = Vec::new();
    let mut first = None;
    let mut submitted = 0;
    let mut maximum = 0;
    #[derive(Default)]
    struct BurstFrame {
        number: usize,
        poll: Duration,
        paint: Duration,
        textures: Duration,
        ui: Duration,
        tessellate: Duration,
        elapsed: Duration,
        saved: usize,
        submitted: usize,
    }
    let mut frames = 0;
    for i in 0..count {
        let center = grid.position(i);
        canvas
            .editor
            .paste_from(&canvas.worker, center, move || screenshot(i));
        canvas.editor.finish(&canvas.worker);
    }
    let enqueue = clock.elapsed();
    canvas.editor.zoom(zoom, None);
    loop {
        let elapsed = clock.elapsed();
        eyre::ensure!(elapsed < deadline, "Image queue stalled");
        // Pan under load, then let a stationary view request its final
        // detail. A camera moving forever intentionally defers that work.
        if durable.is_none() {
            let mut view = canvas.editor.doc.viewport;
            let offset = (elapsed.as_secs_f64() / 0.280).sin() * 45. / zoom;
            view.center = grid.center(offset);
            canvas.editor.view(view);
        }
        let mut frame = BurstFrame {
            number: frames + 1,
            ..Default::default()
        };
        let start = Instant::now();
        let mut output = canvas.worker.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, canvas.size)),
                max_texture_side: Some(Drawing::MAX_TEXTURE_SIDE),
                ..Default::default()
            },
            |ui| {
                let step = Instant::now();
                canvas.editor.poll(&mut canvas.textures);
                frame.poll += step.elapsed();
                let step = Instant::now();
                canvas.area = canvas
                    .editor
                    .draw(ui, &canvas.worker, &mut canvas.textures, true);
                frame.paint += step.elapsed();
                let step = Instant::now();
                canvas
                    .textures
                    .finish_pass(ui.ctx(), &canvas.worker.store.assets());
                frame.textures += step.elapsed();
            },
        );
        frame.ui = start.elapsed();
        let bytes = upload_bytes(&output);
        output.textures_delta.clear();
        let tessellate = Instant::now();
        let primitives = canvas
            .worker
            .ctx
            .tessellate(output.shapes, output.pixels_per_point);
        let painted_at = clock.elapsed();
        let check = Instant::now();
        frame.saved = canvas.editor.summary.elements;
        let shown = grid.observe(
            &primitives,
            canvas.area,
            canvas.editor.doc.viewport,
            frame.number,
            frame.saved,
        );
        // Include freeing the meshes in the CPU sample as before. Exclude
        // only the work used to audit which tiles actually reached egui.
        let audit = check.elapsed();
        drop(primitives);
        frame.tessellate = tessellate.elapsed() - audit;
        frame.elapsed = start.elapsed() - audit;
        frame.submitted = bytes;
        samples.push(frame);
        submitted += bytes;
        maximum = maximum.max(bytes);
        assert!(bytes <= CanvasTextures::PER_FRAME);
        peak_resident = peak_resident.max(canvas.textures.bytes());
        assert!(peak_resident <= CanvasTextures::BUDGET);
        let allocated = canvas
            .worker
            .ctx
            .tex_manager()
            .read()
            .allocated()
            .filter(|(_, meta)| meta.name.starts_with("canvas-"))
            .map(|(_, meta)| meta.bytes_used())
            .sum::<usize>();
        peak_allocated = peak_allocated.max(allocated);
        peak_meshes = peak_meshes.max(grid.meshes);
        assert!(allocated <= CanvasTextures::BUDGET + CanvasTextures::PER_FRAME);
        assert!(
            canvas.editor.conflict.is_none(),
            "{:?}",
            canvas.editor.conflict
        );
        assert!(canvas.editor.error.is_none(), "{:?}", canvas.editor.error);
        let saved = canvas.editor.summary.elements;
        assert_eq!(saved + canvas.editor.pastes.len(), count);
        if saved > 0 {
            first_saved.get_or_insert(painted_at);
        }
        if saved >= count.div_ceil(2) {
            half.get_or_insert(painted_at);
        }
        frames += 1;
        if shown > 0 {
            first.get_or_insert(painted_at);
        }
        if shown >= count.div_ceil(2) {
            half_visible.get_or_insert(painted_at);
        }
        if shown == count {
            all_visible.get_or_insert(painted_at);
        }
        if !canvas.editor.busy && !canvas.editor.saving {
            durable.get_or_insert(painted_at);
            if shown == count && canvas.textures.settled() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(12)).await;
    }
    let total = clock.elapsed();
    canvas.drain().await?;
    assert_eq!(canvas.editor.doc.drawing().elements.len(), count);
    assert_eq!(canvas.editor.summary.revision.number, count as u64);
    assert_eq!(canvas.textures.source_decodes(), 0);
    let saved = canvas.worker.store.open(canvas.editor.summary.id)?;
    assert_eq!(saved.document.drawing().elements.len(), count);
    let elements = &saved.document.drawing().elements;
    let mut assets = HashSet::new();
    for (index, item) in elements.iter().enumerate() {
        let [x, y] = item.bounds.center();
        let [cx, cy] = grid.position(index);
        assert!(
            (x - cx).hypot(y - cy) < 1e-6,
            "paste order changed at {index}"
        );
        let digest = saved
            .document
            .scene()
            .asset(item.file_id.as_ref().unwrap())
            .unwrap()
            .digest()
            .unwrap();
        assets.insert(digest);
        assert!(
            canvas.textures.get(digest).is_some(),
            "No resident texture for {digest}"
        );
        // Sample the unscaled source after timing, outside the UI path.
        if index == 0 || index == count / 2 || index == count - 1 {
            let bytes = canvas.worker.store.assets().read(digest)?;
            let (pixels, _) = CanvasRaster::decode(&bytes)?;
            let original = screenshot(index)?;
            assert_eq!(pixels.size(), original.size());
            assert!(
                pixels.bytes() == original.bytes(),
                "changed pixels at {index}"
            );
        }
    }
    assert_eq!(assets.len(), count);
    let store = &canvas.worker.store;
    assert_eq!(store.history(saved.summary.id)?.len(), count + 1);
    let undo = store.change_history(&saved, CanvasHistoryAction::Undo)?;
    assert_eq!(undo.document.drawing().elements, elements[..count - 1]);
    let redo = store.change_history(&undo, CanvasHistoryAction::Redo)?;
    assert_eq!(redo.document.drawing(), saved.document.drawing());
    // Include startup in all percentiles. Report both the worst frame
    // and the worst subsequent frame, even when the first is the slowest.
    let ms = |duration: Duration| duration.as_secs_f64() * 1000.;
    let slowest = samples.iter().max_by_key(|frame| frame.elapsed).unwrap();
    let empty = BurstFrame::default();
    let later = samples
        .iter()
        .skip(1)
        .max_by_key(|frame| frame.elapsed)
        .unwrap_or(&empty);
    let breakdown = |name: &str, frame: &BurstFrame| {
        format!(
            "{name}_frame={} {name}_ui_ms={:.3} {name}_saved={} {name}_upload_bytes={} \
         {name}_poll_ms={:.3} {name}_paint_ms={:.3} {name}_textures_ms={:.3} {name}_tessellate_ms={:.3}",
            frame.number,
            ms(frame.ui),
            frame.saved,
            frame.submitted,
            ms(frame.poll),
            ms(frame.paint),
            ms(frame.textures),
            ms(frame.tessellate)
        )
    };
    let mut durations = samples.iter().map(|s| ms(s.elapsed)).collect::<Vec<_>>();
    let p95 = |phase: fn(&BurstFrame) -> Duration| {
        let mut times = samples.iter().map(|s| ms(phase(s))).collect::<Vec<_>>();
        percentile(&mut times, 95)
    };
    println!(
        "CTCANVAS burst={count} shared={shared} zoom={zoom:.6} enqueue_ms={:.2} first_visible_ms={:.2} \
         half_saved_s={:.2} durable_s={:.2} elapsed_s={:.2} frames={frames} \
         p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3} first_frame_ms={:.3} later_max_ms={:.3} \
         {} {} poll_p95_ms={:.3} paint_p95_ms={:.3} textures_p95_ms={:.3} tessellate_p95_ms={:.3} \
         over_60hz={} submitted_mib={:.2} max_frame_mib={:.2} peak_resident_mib={:.2} resident_mib={:.2} \
         first_saved_ms={:.2} half_visible_s={:.2} all_visible_s={:.2} previewed={} peak_allocated_mib={:.2} \
         source_decodes={} requests={} uploads={} peak_meshes={peak_meshes} final_meshes={}",
        ms(enqueue),
        ms(first.unwrap()),
        half.unwrap().as_secs_f64(),
        durable.unwrap().as_secs_f64(),
        total.as_secs_f64(),
        percentile(&mut durations, 50),
        percentile(&mut durations, 95),
        percentile(&mut durations, 99),
        ms(slowest.elapsed),
        ms(samples[0].elapsed),
        ms(later.elapsed),
        breakdown("slowest", slowest),
        breakdown("later", later),
        p95(|frame| frame.poll),
        p95(|frame| frame.paint),
        p95(|frame| frame.textures),
        p95(|frame| frame.tessellate),
        durations.iter().filter(|&&ms| ms > 1000. / 60.).count(),
        submitted as f64 / 1048576.,
        maximum as f64 / 1048576.,
        peak_resident as f64 / 1048576.,
        canvas.textures.bytes() as f64 / 1048576.,
        ms(first_saved.unwrap()),
        half_visible.unwrap().as_secs_f64(),
        all_visible.unwrap().as_secs_f64(),
        grid.previewed,
        peak_allocated as f64 / 1048576.,
        canvas.textures.source_decodes(),
        canvas.textures.requests(),
        canvas.textures.uploads(),
        grid.meshes,
    );
    canvas.worker.tracker.finish(scope).await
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
async fn layer_keys_and_menu_preserve_selection_and_undo_the_paint_order() -> Result<()> {
    fn order(canvas: &Drawing) -> Vec<CanvasElementKind> {
        canvas
            .editor
            .doc
            .drawing()
            .elements
            .iter()
            .map(|e| e.kind)
            .collect()
    }

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.size = vec2(620., 500.);
            canvas.frame(Vec::new());
            for key in [Key::R, Key::D, Key::O] {
                canvas.key(key, Modifiers::NONE);
                canvas.drag(pos2(160., 120.), pos2(474., 328.), PointerButton::Primary);
            }
            canvas.drain().await?;
            let r = CanvasElementKind::Rectangle;
            let d = CanvasElementKind::Diamond;
            let o = CanvasElementKind::Ellipse;
            assert_eq!(order(&canvas), [r, d, o]);
            let chosen = canvas.editor.doc.selection.clone();
            let end = if cfg!(target_os = "macos") {
                Modifiers::ALT
            } else {
                Modifiers::SHIFT
            };
            let command = Modifiers::COMMAND;
            // egui-winit delivers both the logical key and its physical
            // position. A logical zoom command must not reorder a shape.
            let zoom = canvas.editor.doc.viewport.zoom;
            for (key, physical, factor) in [
                (Key::Plus, Key::CloseBracket, 1.2),
                (Key::Minus, Key::OpenBracket, 1.),
                (Key::Equals, Key::CloseBracket, 1.2),
                (Key::Num0, Key::OpenBracket, 1.),
            ] {
                canvas.frame_with(
                    [true, false]
                        .into_iter()
                        .map(|pressed| Event::Key {
                            key,
                            physical_key: Some(physical),
                            pressed,
                            modifiers: command,
                            repeat: false,
                        })
                        .collect(),
                    command,
                );
                assert!((canvas.editor.doc.viewport.zoom - zoom * factor).abs() < 1e-9);
                assert_eq!(order(&canvas), [r, d, o]);
            }
            if !cfg!(target_os = "macos") {
                canvas.key(Key::OpenBracket, Modifiers::CTRL | Modifiers::ALT);
                assert_eq!(order(&canvas), [r, d, o]);
            }
            canvas.key(Key::OpenBracket, command);
            assert_eq!(order(&canvas), [r, o, d]);
            canvas.key(Key::OpenCurlyBracket, command | end);
            assert_eq!(order(&canvas), [o, r, d]);
            canvas.key(Key::CloseBracket, command);
            assert_eq!(order(&canvas), [r, o, d]);
            canvas.key(Key::CloseCurlyBracket, command | end);
            assert_eq!(order(&canvas), [r, d, o]);
            assert_eq!(canvas.editor.doc.selection, chosen);
            canvas.drain().await?;

            let more = canvas.menu_position("More");
            canvas.click(more);
            let layer = canvas.menu_position("Layer");
            for _ in 0..6 {
                canvas.frame(vec![Event::PointerMoved(layer)]);
            }
            let back = canvas.menu_position("Send to back");
            canvas.click(back);
            canvas.drain().await?;
            assert_eq!(order(&canvas), [o, r, d]);
            canvas.key(Key::Z, command);
            canvas.drain().await?;
            assert_eq!(order(&canvas), [r, d, o]);
            canvas.key(Key::Z, command | Modifiers::SHIFT);
            canvas.drain().await?;
            assert_eq!(order(&canvas), [o, r, d]);
            let saved = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(saved.document.drawing().elements[2].kind, d);
            assert_eq!(saved.document.selection, chosen);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn translucent_arrow_leaves_the_open_circle_clear_and_style_is_one_undo() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasPathEnd;
    use cloud_terrastodon_excalidraw::ExcalidrawArrowhead;
    use eframe::egui::Shape;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.size = vec2(600., 470.);
            canvas.frame(Vec::new());
            canvas.key(Key::A, Modifiers::NONE);
            canvas.drag(pos2(128., 205.), pos2(442., 205.), PointerButton::Primary);
            canvas.editor.act(CanvasAction::Arrowhead {
                at: CanvasPathEnd::Start,
                shape: Some(ExcalidrawArrowhead::CircleOutline),
            });
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let before = canvas.editor.summary.revision.number;
            let style = canvas.menu_position("Style");
            canvas.click(style);
            let opacity = canvas.menu_position("Opacity");
            for _ in 0..6 {
                canvas.frame(vec![Event::PointerMoved(opacity)]);
            }
            let half = canvas.menu_position("50%");
            canvas.click(half);
            canvas.drain().await?;
            let saved = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(saved.summary.revision.number, before + 1);
            assert_eq!(saved.document.selected().unwrap().opacity, 0.5);
            let output = canvas.frame(Vec::new());
            let shaft = output
                .shapes
                .iter()
                .find_map(|part| {
                    if let Shape::Path(path) = &part.shape
                        && !path.closed
                        && let [a, b] = path.points.as_slice()
                        && (a.y - 205.).abs() < 0.1
                        && (b.x - 442.).abs() < 0.1
                    {
                        return Some(*a);
                    }
                    None
                })
                .expect("Expected a shaft ending at the arrow tip");
            assert!(shaft.x > 132. && shaft.x < 142., "start {shaft:?}");
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            let restored = canvas.editor.doc.selected().unwrap();
            assert_eq!(restored.opacity, 1.);
            assert_eq!(
                restored.start_arrowhead,
                Some(ExcalidrawArrowhead::CircleOutline)
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn arrow_style_menu_distinguishes_uniform_and_mixed_ends() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasPathEnd;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::A, Modifiers::NONE);
            canvas.drag(pos2(148., 195.), pos2(460., 195.), PointerButton::Primary);
            canvas.key(Key::D, Modifiers::COMMAND);
            canvas.editor.act(CanvasAction::Arrowhead {
                at: CanvasPathEnd::End,
                shape: None,
            });
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selection.len(), 2);
            let style = canvas.menu_position("Style");
            canvas.click(style);
            canvas.menu_position("Start  ·  None");
            canvas.menu_position("End  ·  Mixed");
            canvas.menu_position("Opacity  ·  100%");
            let frame = canvas.frame(Vec::new());
            assert!(!frame.shapes.iter().any(|part| matches!(
                &part.shape, eframe::egui::Shape::Text(text) if text.galley.text() == "Fill"
            )));
            canvas.click(style);
            let id = canvas.editor.doc.selection[0].clone();
            canvas.editor.act(CanvasAction::Select { ids: vec![id] });
            canvas.editor.act(CanvasAction::Style {
                stroke: None,
                fill: None,
                weight: None,
                pattern: None,
                rounded: None,
                opacity: Some(40u8.try_into()?),
            });
            canvas.editor.act(CanvasAction::SelectAll);
            canvas.frame(vec![]);
            canvas.drain().await?;
            let style = canvas.menu_position("Style");
            canvas.click(style);
            let opacity = canvas.menu_position("Opacity  ·  Mixed");
            for _ in 0..6 {
                canvas.frame(vec![Event::PointerMoved(opacity)]);
            }
            let half = canvas.menu_position("50%");
            canvas.click(half);
            canvas.drain().await?;
            let style = canvas.menu_position("Style");
            canvas.click(style);
            canvas.menu_position("Opacity  ·  50%");
            assert!(
                canvas
                    .editor
                    .doc
                    .drawing()
                    .elements
                    .iter()
                    .all(|e| e.opacity == 0.5)
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn marker_picker_updates_one_endpoint_and_undo_restores_the_original() -> Result<()> {
    use cloud_terrastodon_excalidraw::ExcalidrawArrowhead;
    use eframe::egui::Shape;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.size = vec2(580., 460.);
            canvas.frame(Vec::new());
            canvas.key(Key::A, Modifiers::NONE);
            canvas.drag(pos2(100., 195.), pos2(364., 195.), PointerButton::Primary);
            canvas.drain().await?;
            let style = canvas.menu_position("Style");
            canvas.click(style);
            let start = canvas.menu_position("Start");
            for _ in 0..6 {
                canvas.frame(vec![Event::PointerMoved(start)]);
            }
            let output = canvas.frame(Vec::new());
            // Relationship markers also contain circles. Use the visible
            // caption to choose the standalone open circle.
            let circles = output
                .shapes
                .iter()
                .filter_map(|part| {
                    if let Shape::Path(path) = &part.shape
                        && path.closed
                        && path.points.len() > 20
                    {
                        let rect = Rect::from_points(&path.points);
                        if part.clip_rect.contains_rect(rect)
                            && rect.width() > 8.
                            && rect.width() < 14.
                        {
                            return Some(rect.center());
                        }
                    }
                    None
                })
                .collect::<Vec<_>>();
            let mut labels = Vec::new();
            let marker = circles
                .into_iter()
                .find(|&pos| {
                    canvas.frame(vec![Event::PointerMoved(pos)]);
                    let frame = canvas.frame(Vec::new());
                    for part in frame.shapes {
                        if let Shape::Text(t) = part.shape {
                            if t.galley.text() == "Open circle" {
                                return true;
                            }
                            labels.push(t.galley.text().to_owned());
                        }
                    }
                    false
                })
                .unwrap_or_else(|| panic!("No open circle in marker menu: {labels:?}"));
            canvas.click(marker);
            canvas.drain().await?;
            let saved = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(saved.summary.revision.number, 2);
            let arrow = &saved.document.drawing().elements[0];
            assert_eq!(
                arrow.start_arrowhead,
                Some(ExcalidrawArrowhead::CircleOutline)
            );
            assert_eq!(arrow.end_arrowhead, Some(ExcalidrawArrowhead::Arrow));
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            let original = &canvas.editor.doc.drawing().elements[0];
            assert!(original.start_arrowhead.is_none());
            assert_eq!(original.end_arrowhead, Some(ExcalidrawArrowhead::Arrow));
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn icon_picker_sorts_by_area_and_inserts_clicked_organization() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasIconKey;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.size = vec2(780., 620.);
            canvas.frame(vec![]);
            canvas.key(Key::Q, Modifiers::ALT);
            canvas.frame(vec![]);
            canvas.frame(vec![Event::Text("DevOps".into())]);
            canvas.menu_position("Icon ↕");
            canvas.menu_position("Name ↕");
            let area = canvas.menu_position("Area ↕");
            canvas.click(area);
            canvas.menu_position("Area ↑");
            canvas.click(area);
            canvas.menu_position("Area ↓");
            let organization = canvas.menu_position("Azure DevOps org");
            canvas.click(organization);
            canvas.drain().await?;
            let item = canvas.editor.doc.selected().unwrap();
            let asset = canvas
                .editor
                .doc
                .scene()
                .asset(item.file_id.as_ref().unwrap())
                .unwrap();
            let bytes = canvas.worker.store.assets().read(asset.digest().unwrap())?;
            assert_eq!(
                bytes,
                "AzureDevOpsOrganizationIcon"
                    .parse::<CanvasIconKey>()?
                    .artwork()?
                    .1
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn icon_shortcut_scrolls_the_virtual_list_and_inserts_the_fuzzy_result() -> Result<()> {
    use super::canvas_dialog::CanvasDialog;
    use cloud_terrastodon_excalidraw::CanvasIcon;
    use cloud_terrastodon_excalidraw::CanvasIconKey;
    use eframe::egui::Shape;
    CancellationToken::new().with_async_scope(async |scope| {
        let temp = tempfile::tempdir()?;
        let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
        canvas.size = vec2(700., 540.);
        canvas.frame(vec![]);
        canvas.key(Key::Q, Modifiers::ALT);
        let list = CanvasIcon::search("")?;
        let last = list.last().unwrap();
        let visible = |output: FullOutput, name: &str| output.shapes.iter().any(|part| {
            matches!(&part.shape, Shape::Text(t) if t.galley.text().contains(name)
                && part.clip_rect.contains(t.pos + t.galley.size() / 2.))
        });
        assert!(matches!(canvas.editor.dialog, Some(CanvasDialog::Icons { .. })));
        assert!(!visible(canvas.frame(vec![]), &last.name));
        for _ in 1..list.len() {
            canvas.key(Key::ArrowDown, Modifiers::NONE);
        }
        let selected = matches!(&canvas.editor.dialog, Some(CanvasDialog::Icons { selected, .. }) if *selected + 1 == list.len());
        assert!(selected);
        assert!(visible(canvas.frame(vec![]), &last.name), "Missing {}", last.name);
        canvas.frame(vec![Event::Text("strg acct".into())]);
        assert!(visible(canvas.frame(vec![]), "Storage account"));
        canvas.key(Key::Enter, Modifiers::NONE);
        canvas.drain().await?;
        let item = canvas.editor.doc.selected().unwrap();
        let asset = canvas.editor.doc.scene().asset(item.file_id.as_ref().unwrap()).unwrap();
        let bytes = canvas.worker.store.assets().read(asset.digest().unwrap())?;
        assert_eq!(bytes, "AzureStorageAccountIcon".parse::<CanvasIconKey>()?.svg()?.as_bytes());
        canvas.worker.tracker.finish(&scope).await
    }).await
}

#[tokio::test]
async fn clearing_an_existing_label_in_the_dialog_is_undoable_and_empty_image_paths_stay_open()
-> Result<()> {
    use super::canvas_dialog::CanvasDialog;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(120., 250.), pos2(320., 350.), PointerButton::Primary);
            let owner = canvas.editor.doc.selected().unwrap().id.clone();
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(matches!(
                canvas.editor.dialog,
                Some(CanvasDialog::Label { .. })
            ));
            canvas.frame(vec![Event::Text("Visible".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.key(Key::Backspace, Modifiers::NONE);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            assert!(canvas.editor.dialog.is_none());
            assert!(canvas.editor.doc.drawing().label_for(&owner).is_none());
            canvas.drain().await?;
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(
                canvas
                    .editor
                    .doc
                    .drawing()
                    .label_for(&owner)
                    .unwrap()
                    .text
                    .as_deref(),
                Some("Visible")
            );
            canvas.key(Key::Num9, Modifiers::NONE);
            canvas.frame(vec![Event::Text("\"  \"".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(matches!(
                canvas.editor.dialog,
                Some(CanvasDialog::Image { .. })
            ));
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.drain().await?;
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn han_labels_activate_one_local_fallback_and_survive_editing_and_undo() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasFallbackFont;
    use cloud_terrastodon_ui_shell::portal_typography::build_font_definitions;
    use cloud_terrastodon_ui_shell::portal_typography::canvas_font_family;
    use eframe::egui::FontId;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let ctx = canvas.worker.ctx.clone();
            ctx.set_fonts(build_font_definitions());
            canvas.frame(vec![]);
            let family = canvas_font_family();
            let original = ctx.fonts(|fonts| fonts.definitions().families[&family].clone());
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(120., 250.), pos2(320., 350.), PointerButton::Primary);
            let owner = canvas.editor.doc.selected().unwrap().id.clone();
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![Event::Text("Café ".into())]);
            canvas.frame(vec![]);
            ctx.fonts(|fonts| assert_eq!(fonts.definitions().families[&family], original));

            canvas.frame(vec![Event::Text("春\n春".into())]);
            canvas.frame(vec![]);
            // A cold probe runs on a worker. Rendering continues using the
            // bundled stack until the worker requests another frame.
            timeout(Duration::from_secs(10), async {
                while !CanvasFallbackFont::checked() {
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            canvas.frame(vec![]);
            canvas.frame(vec![]);
            let available = CanvasFallbackFont::cached().is_some();
            let check = || {
                ctx.fonts_mut(|fonts| {
                    let chain = &fonts.definitions().families[&family];
                    assert!(chain.starts_with(&original));
                    assert_eq!(chain.len(), original.len() + usize::from(available));
                    if available {
                        assert!(fonts.has_glyph(&FontId::new(18., family.clone()), '春'));
                    }
                })
            };
            check();
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.drain().await?;
            // Rebuilding the host definitions loses the dynamic registration.
            // The portal queues set_fonts for the new heading in the
            // same pass as both lines request the missing fallback face.
            canvas.typography = Some(ShellThemeTypography {
                heading_font: Some(original[0].clone()),
                ..Default::default()
            });
            let initial = build_font_definitions();
            let heading = ShellThemeTypography::theme_heading_family();
            assert_ne!(initial.families[&heading][0], original[0]);
            ctx.set_fonts(initial);
            // Inspect the very next pass after the registration request.
            // A third pass could conceal a lost update by retrying it.
            canvas.frame(vec![]);
            canvas.frame(vec![]);
            check();
            ctx.fonts(|fonts| {
                assert_eq!(fonts.definitions().families[&heading][0], original[0]);
            });
            // Rebuild just the family and retain the installed face. In
            // the same pass, choose a different heading in the portal.
            // Repeat with the new theme cached and check both families.
            canvas.typography = Some(ShellThemeTypography {
                heading_font: Some("Hack".to_owned()),
                ..Default::default()
            });
            for _ in 0..2 {
                let mut definitions = ctx.fonts(|fonts| fonts.definitions().clone());
                definitions
                    .families
                    .insert(family.clone(), original.clone());
                ctx.set_fonts(definitions);
                canvas.frame(vec![]);
                canvas.frame(vec![]);
                check();
                ctx.fonts(|fonts| {
                    assert_eq!(fonts.definitions().families[&heading][0], "Hack");
                });
            }
            let drawing = canvas.editor.doc.drawing();
            assert_eq!(
                drawing.label_for(&owner).unwrap().text.as_deref(),
                Some("Café 春\n春")
            );
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.drawing().label_for(&owner).is_none());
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
                    ui.id(),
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

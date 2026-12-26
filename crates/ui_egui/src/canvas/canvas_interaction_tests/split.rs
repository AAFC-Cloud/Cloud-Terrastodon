use super::*;
use crate::canvas::CanvasLibrary;
use crate::canvas::CanvasView;
use crate::canvas::canvas_ui::owns_editor;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_ui_shell::portal_split_side::PortalSplitSide;
use eframe::egui::Align;
use eframe::egui::Layout;
use eframe::egui::UiBuilder;

fn press(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[tokio::test]
async fn one_selected_pane_owns_both_the_release_and_the_saved_view() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let id = canvas.editor.summary.id;
            let mut tabs = PortalTabs::default();
            let target = CanvasView::Editor.target(id);
            tabs.open(target.clone());
            let left = tabs.active_id();
            let right =
                tabs.open_in_split(target.clone(), tabs.active_pane(), PortalSplitSide::Right);
            let left_box = Rect::from_min_size(Pos2::ZERO, vec2(472., 610.));
            let right_box = Rect::from_min_size(pos2(480., 0.), vec2(880., 700.));
            let mut draw = |canvas: &mut Drawing, reverse: bool, events: Vec<Event>| {
                let mut panes = [(left, left_box), (right, right_box)];
                if reverse {
                    panes.reverse();
                }
                canvas.time += 0.075;
                let raw = RawInput {
                    screen_rect: Some(left_box.union(right_box)),
                    time: Some(canvas.time),
                    events,
                    ..Default::default()
                };
                let ctx = &canvas.worker.ctx;
                let mut output = ctx.run_ui(raw, |ui| {
                    for (tab, rect) in panes {
                        tabs.set_active_for_render(tab);
                        let owns = owns_editor(&tabs, true);
                        assert_eq!(owns, tab == right);
                        let mut pane = ui.new_child(
                            UiBuilder::new()
                                .id_salt(tab)
                                .max_rect(rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        pane.shrink_clip_rect(rect);
                        let area = canvas.editor.draw(
                            &mut pane,
                            &canvas.worker,
                            &mut canvas.textures,
                            owns,
                        );
                        if owns {
                            canvas.area = area;
                        }
                    }
                    canvas
                        .textures
                        .finish_pass(ctx, &canvas.worker.store.assets());
                });
                output.textures_delta.clear();
            };
            canvas.editor.focus = true;
            draw(&mut canvas, false, vec![]);
            draw(&mut canvas, true, vec![]);
            let before = canvas.editor.doc.viewport;
            assert_eq!(before.size[0], f64::from(canvas.area.width()));
            let a = canvas.area.center();
            let b = a + vec2(125., 64.);
            canvas
                .editor
                .choose(CanvasTool::Draw(CanvasElementKind::Rectangle));
            draw(
                &mut canvas,
                true,
                vec![
                    Event::PointerMoved(a),
                    press(a, PointerButton::Primary, true),
                ],
            );
            draw(&mut canvas, true, vec![Event::PointerMoved(b)]);
            draw(
                &mut canvas,
                false,
                vec![press(b, PointerButton::Primary, false)],
            );
            let rect = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!(
                [rect.x, rect.y, rect.width, rect.height],
                [0., 0., 125., 64.]
            );
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            for reverse in [true, false, true, false] {
                draw(&mut canvas, reverse, vec![]);
                assert!(!canvas.editor.pending_save());
                assert_eq!(canvas.editor.doc.viewport, before);
            }
            let saved = canvas.worker.store.open(id)?;
            assert_eq!(saved.document.viewport, before);
            assert_eq!(canvas.worker.store.history(id)?.len(), 2);

            // Only the active pane can update a held keyboard gesture.
            // Painting the other pane first or last must not consume it.
            let modifiers = Modifiers::COMMAND | Modifiers::CTRL;
            let key = |pressed| Event::Key {
                key: Key::ArrowDown,
                physical_key: Some(Key::ArrowDown),
                pressed,
                modifiers,
                repeat: false,
            };
            for reverse in [false, true] {
                draw(
                    &mut canvas,
                    reverse,
                    vec![Event::ModifiersChanged(modifiers), key(true), key(false)],
                );
                assert!(canvas.editor.gesture_surface.is_some());
                assert_eq!(canvas.editor.doc.drawing().elements.len(), 1);
                assert_eq!(canvas.editor.doc.viewport, before);
            }
            draw(
                &mut canvas,
                false,
                vec![Event::ModifiersChanged(Modifiers::NONE)],
            );
            assert!(canvas.editor.gesture_surface.is_none());
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 5);
            canvas.drain().await?;
            let branch = canvas.worker.store.open(id)?;
            assert_eq!(branch.document.viewport, canvas.editor.doc.viewport);
            assert_eq!(branch.document.viewport.size, before.size);
            assert_eq!(canvas.worker.store.history(id)?.len(), 3);

            // Next, switching to a different surface during a preview must
            // cancel it even if command is released in the transition.
            draw(
                &mut canvas,
                true,
                vec![Event::ModifiersChanged(modifiers), key(true), key(false)],
            );
            assert!(canvas.editor.gesture_surface.is_some());
            canvas.frame(Vec::new());
            assert!(canvas.editor.gesture_surface.is_none());
            assert!(canvas.editor.gesture.is_none());
            assert!(canvas.editor.doc.same_content(&branch.document));
            tabs.select(tabs.index_of(left).unwrap());
            assert!(owns_editor(&tabs, false));
            tabs.open_in_new_window(target, None, vec2(420., 490.));
            assert!(owns_editor(&tabs, true));
            assert!(!owns_editor(&tabs, false));
            let secondary = tabs.active_id();
            let secondary_window = tabs.active_window();
            tabs.set_active_window_for_render(
                cloud_terrastodon_ui_shell::portal_window_id::PortalWindowId::ROOT,
            );
            tabs.navigate_current(PortalTabTarget::CanvasFolders);
            tabs.set_active_for_render(secondary);
            assert!(owns_editor(&tabs, false));
            tabs.set_active_window_for_render(secondary_window);
            assert!(owns_editor(&tabs, false));
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[test]
fn middle_panel_press_requires_a_recent_hit_on_the_same_drawing() -> Result<()> {
    use crate::canvas::canvas_surface::CanvasSurface;

    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let snapshot = store.create("Pan".parse()?, None, CanvasScene::blank()?)?;
    let id = snapshot.summary.id;
    let mut library = CanvasLibrary::new(store);
    library.editors.insert(id, CanvasEditor::new(snapshot));
    let target = CanvasView::Editor.target(id);
    let other = CanvasView::History.target(id);
    let tabs = PortalTabs::default();
    let pane = tabs.active_pane();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(850., 530.));
    let area = screen.shrink(68.);
    let ctx = Context::default();
    for (pointer, hit, remember) in [
        (area.center(), false, true),
        (area.center(), true, true),
        (pos2(40., 115.), false, true),
        (pos2(300., 35.), false, true),
        (area.center(), true, false),
        (area.center(), false, false),
    ] {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                events: vec![Event::PointerMoved(pointer)],
                ..Default::default()
            },
            |ui| {
                assert_eq!(library.pan_target(ui, pane, &target), hit);
                assert!(!library.pan_target(ui, pane, &other));
                if remember {
                    CanvasSurface::remember(ui, pane, id, area);
                }
            },
        );
        output.textures_delta.clear();
    }
    Ok(())
}

#[tokio::test]
async fn hidden_or_conflicted_drawing_cancels_only_the_live_pointer_gesture() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let a = canvas.area.center();
            let b = a + vec2(120., 60.);
            canvas.key(Key::R, Modifiers::NONE);
            canvas.pointer(a, PointerButton::Primary, true);
            canvas.frame(vec![Event::PointerMoved(b)]);
            assert!(canvas.editor.gesture.is_some());
            canvas.editor.conflict = Some("Concurrent edit".into());
            canvas.pointer(b, PointerButton::Primary, false);
            assert!(canvas.editor.gesture.is_none());
            assert!(canvas.editor.doc.drawing().elements.is_empty());
            canvas.editor.conflict = None;
            canvas.key(Key::A, Modifiers::NONE);
            canvas.click(a);
            let path = canvas.editor.path.clone();
            assert!(!path.is_empty());
            canvas.pointer(b, PointerButton::Middle, true);
            let id = canvas.editor.summary.id;
            let mut library = CanvasLibrary::new(canvas.worker.store.clone());
            library.editors.insert(id, canvas.editor);
            library.finish_frame(&canvas.worker.ctx);
            assert!(library.editors[&id].gesture.is_some());
            // The next pass visits History instead of Editor.
            library.finish_frame(&canvas.worker.ctx);
            let editor = &library.editors[&id];
            assert!(editor.gesture.is_none());
            assert!(editor.gesture_surface.is_none());
            assert_eq!(editor.path, path);
            assert!(editor.doc.drawing().elements.is_empty());
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[test]
fn completion_is_bound_to_the_original_visit_not_the_current_drawing() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let head = store.create("Origin".parse()?, None, CanvasScene::blank()?)?;
    let mut library = CanvasLibrary::new(store);
    let mut tabs = PortalTabs::default();
    tabs.open(PortalTabTarget::Page(PortalPage::Excalidraw));
    let origin = tabs.active_id();
    library.record_origin(&tabs);
    assert!(library.at_origin(&tabs));
    tabs.open_in_split(
        CanvasView::Editor.target(head.summary.id),
        tabs.active_pane(),
        PortalSplitSide::Right,
    );
    assert!(!library.at_origin(&tabs));
    tabs.select(tabs.index_of(origin).unwrap());
    assert!(library.at_origin(&tabs));
    tabs.navigate_current(PortalTabTarget::CanvasFolders);
    assert!(!library.at_origin(&tabs));
    assert!(tabs.back());
    assert!(!library.at_origin(&tabs));
    Ok(())
}

#[tokio::test]
async fn overlapping_buttons_do_not_finish_or_replace_the_original_drag() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let a = canvas.area.center();
            let b = a + vec2(160., 100.);
            let middle = PointerButton::Middle;
            let primary = PointerButton::Primary;
            canvas.key(Key::R, Modifiers::NONE);
            for (first, second) in [(middle, primary), (primary, middle)] {
                canvas.pointer(a, first, true);
                canvas.pointer(a + vec2(20., 20.), second, true);
                canvas.pointer(a + vec2(30., 30.), second, false);
                assert_eq!(canvas.editor.gesture.as_ref().unwrap().button(), first);
                assert!(canvas.editor.doc.drawing().elements.is_empty());
                canvas.pointer(b, first, false);
                assert!(canvas.editor.gesture.is_none());
                assert_eq!(canvas.editor.doc.viewport.center, [-160., -100.]);
            }
            let item = canvas.editor.doc.selected().unwrap();
            assert_eq!([item.bounds.width, item.bounds.height], [160., 100.]);
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            assert_eq!(
                canvas.worker.store.history(canvas.editor.summary.id)?.len(),
                2
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn a_press_in_the_zoom_frame_uses_the_painted_coordinates() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::R, Modifiers::NONE);
            let a = canvas.area.center() + vec2(120., 60.);
            let b = a + vec2(120., 60.);
            let key = |pressed| Event::Key {
                key: Key::Plus,
                physical_key: None,
                pressed,
                modifiers: Modifiers::COMMAND,
                repeat: false,
            };
            canvas.frame(vec![
                key(true),
                key(false),
                Event::PointerMoved(a),
                press(a, PointerButton::Primary, true),
            ]);
            assert_eq!(canvas.editor.doc.viewport.zoom, 1.2);
            canvas.pointer(b, PointerButton::Primary, false);
            let rect = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!(
                [rect.x, rect.y, rect.width, rect.height],
                [100., 50., 100., 50.]
            );
            canvas.pointer(a, PointerButton::Primary, true);
            canvas.frame(vec![Event::WindowFocused(false)]);
            assert!(canvas.editor.gesture.is_none());
            canvas.drain().await?;
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

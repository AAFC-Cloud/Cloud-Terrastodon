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
            tabs.select(tabs.index_of(left).unwrap());
            assert!(owns_editor(&tabs, false));
            tabs.open_in_new_window(target, None, vec2(420., 490.));
            assert!(owns_editor(&tabs, true));
            assert!(!owns_editor(&tabs, false));
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[test]
fn completion_is_bound_to_the_original_visit_not_the_current_drawing() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let head = store.create("Origin".into(), None, CanvasScene::blank()?)?;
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

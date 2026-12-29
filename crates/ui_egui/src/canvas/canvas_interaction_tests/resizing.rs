use super::*;
use cloud_terrastodon_excalidraw::CanvasRect;

fn viewport_point(canvas: &Drawing, p: Pos2) -> [f64; 2] {
    let d = p - canvas.area.min;
    canvas
        .editor
        .doc
        .viewport
        .world([f64::from(d.x), f64::from(d.y)])
}

fn screen(canvas: &Drawing, at: [f64; 2]) -> Pos2 {
    let [x, y] = canvas.editor.doc.viewport.screen(at);
    canvas.area.min + vec2(x as f32, y as f32)
}

fn resize_preview(canvas: &Drawing) -> CanvasRect {
    let doc = &canvas.editor.doc;
    canvas
        .editor
        .gesture
        .as_ref()
        .unwrap()
        .preview(doc, doc.selected().unwrap())
        .unwrap()
        .bounds
}

#[tokio::test]
async fn alt_draws_shapes_from_center_but_keeps_a_path_start_fixed() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.size = vec2(690., 540.);
            canvas.frame(Vec::new());
            let p = pos2(323., 246.);
            let start = viewport_point(&canvas, p);
            let primary = PointerButton::Primary;
            for (tool, offset, mods, expected) in [
                (Key::R, vec2(77., 46.), Modifiers::ALT, [154., 92.]),
                (
                    Key::D,
                    vec2(-45., 65.),
                    Modifiers::ALT | Modifiers::SHIFT,
                    [130., 130.],
                ),
                (Key::O, vec2(-56., -71.), Modifiers::ALT, [112., 142.]),
            ] {
                canvas.key(tool, Modifiers::NONE);
                canvas.pointer(p, primary, true);
                canvas.frame_with(vec![Event::PointerMoved(p + offset)], mods);
                canvas.pointer_with(p + offset, primary, false, mods);
                canvas.drain().await?;
                let bounds = canvas.editor.doc.selected().unwrap().bounds;
                assert_eq!(bounds.center(), start);
                assert_eq!([bounds.width, bounds.height], expected);
            }
            let from = pos2(93., 179.);
            canvas.key(Key::L, Modifiers::NONE);
            canvas.pointer_with(from, primary, true, Modifiers::ALT);
            canvas.pointer_with(from + vec2(81., -20.), primary, false, Modifiers::ALT);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.selected().unwrap().points[0],
                viewport_point(&canvas, from)
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn releasing_alt_restores_the_original_corner_and_centered_drag_saves_one_edit() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let from = pos2(290., 272.);
            let to = from + vec2(160., 80.);
            let primary = PointerButton::Primary;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(from, to, primary);
            canvas.drain().await?;
            let original = canvas.editor.doc.selected().unwrap().bounds;
            let revision = canvas.editor.summary.revision.number;
            for (p, expected) in [
                (from, eframe::egui::CursorIcon::ResizeNwSe),
                (pos2(to.x, from.y), eframe::egui::CursorIcon::ResizeNeSw),
                (pos2(from.x, to.y), eframe::egui::CursorIcon::ResizeNeSw),
                (to, eframe::egui::CursorIcon::ResizeNwSe),
            ] {
                let output = canvas.frame(vec![Event::PointerMoved(p)]);
                assert_eq!(output.platform_output.cursor_icon, expected);
            }
            // Clicking inside a handle is not a drag.
            canvas.click(to + vec2(4., 3.));
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision);
            let grab = vec2(4., 3.);
            canvas.pointer(to + grab, primary, true);
            let next = to + grab + vec2(20., 30.);
            let mods = Modifiers::ALT | Modifiers::SHIFT;
            canvas.frame_with(vec![Event::PointerMoved(next)], mods);
            let preview = resize_preview(&canvas);
            assert_eq!(preview.center(), original.center());
            assert_eq!([preview.width, preview.height], [280., 140.]);
            canvas.frame_with(vec![Event::PointerMoved(next)], Modifiers::NONE);
            assert_eq!(
                resize_preview(&canvas),
                CanvasRect::between(
                    viewport_point(&canvas, from),
                    viewport_point(&canvas, next - grab)
                )
            );
            canvas.frame_with(vec![Event::PointerMoved(next)], mods);
            assert_eq!(resize_preview(&canvas), preview);
            canvas.pointer_with(next, primary, false, mods);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, preview);
            assert_eq!(canvas.editor.summary.revision.number, revision + 1);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, original);
            canvas.key(Key::Y, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, preview);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn centered_image_resize_respects_proportions_until_shift_is_held() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.paste_from(&canvas.worker, [0., 0.], || {
                CanvasRaster::from_rgba(240, 120, [45, 125, 75, 255].repeat(240 * 120))
            });
            canvas.editor.finish(&canvas.worker);
            canvas.drain().await?;
            canvas.frame(Vec::new());
            let original = canvas.editor.doc.selected().unwrap().bounds;
            let corner = screen(&canvas, [original.x, original.y]);
            let next = corner - vec2(16., 40.);
            let primary = PointerButton::Primary;
            canvas.pointer_with(corner, primary, true, Modifiers::ALT);
            canvas.frame_with(vec![Event::PointerMoved(next)], Modifiers::ALT);
            let locked = resize_preview(&canvas);
            assert_eq!(locked.center(), original.center());
            assert_eq!(locked.width, locked.height * 2.);
            let mods = Modifiers::ALT | Modifiers::SHIFT;
            canvas.frame_with(vec![Event::PointerMoved(next)], mods);
            let free = resize_preview(&canvas);
            assert_eq!(free.center(), original.center());
            assert_eq!(free.width, original.width + 32.);
            assert_eq!(free.height, original.height + 80.);
            canvas.pointer_with(next, primary, false, mods);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, free);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn resizing_onto_an_axis_keeps_the_original_side_until_crossing_it() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let original = CanvasRect::between([-100., -60.], [100., 60.]);
            canvas.editor.actions(&[
                CanvasAction::Shape {
                    kind: CanvasElementKind::Rectangle,
                    bounds: original,
                },
                CanvasAction::Label { text: "Fit".into() },
            ]);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let start = screen(&canvas, [original.x, original.y]);
            let primary = PointerButton::Primary;
            canvas.pointer(start, primary, true);
            for point in [[100., -60.], [-100., 60.]] {
                let target = screen(&canvas, point);
                canvas.frame_with(vec![Event::PointerMoved(target)], Modifiers::SHIFT);
                assert_eq!(resize_preview(&canvas), original, "{point:?}");
            }
            let anchor = screen(&canvas, original.end());
            canvas.frame(vec![Event::PointerMoved(anchor)]);
            let minimum = resize_preview(&canvas);
            assert_eq!(minimum.end(), original.end());
            assert!(minimum.width > 10. && minimum.height > 10.);
            let passed = anchor + vec2(2., 2.);
            canvas.frame(vec![Event::PointerMoved(passed)]);
            let flipped = resize_preview(&canvas);
            assert_eq!([flipped.x, flipped.y], original.end());
            canvas.frame(vec![Event::PointerMoved(anchor)]);
            canvas.pointer(anchor, primary, false);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, minimum);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, original);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn label_minimum_size_respects_the_anchor_in_both_directions() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.actions(&[
                CanvasAction::Shape {
                    kind: CanvasElementKind::Rectangle,
                    bounds: CanvasRect::between([-130., -90.], [130., 90.]),
                },
                CanvasAction::Label {
                    text: "Fit this".into(),
                },
            ]);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let primary = PointerButton::Primary;
            for mods in [Modifiers::NONE, Modifiers::ALT] {
                let owner = canvas.editor.doc.selected().unwrap();
                let original = owner.bounds;
                let start = screen(&canvas, [original.x, original.y]);
                let anchor = if mods.alt {
                    original.center()
                } else {
                    original.end()
                };
                let end = screen(&canvas, [anchor[0] - 6., anchor[1] - 5.]);
                canvas.pointer(start, primary, true);
                canvas.frame_with(vec![Event::PointerMoved(end)], mods);
                let preview = resize_preview(&canvas);
                assert!(preview.width > 12. && preview.height > 10.);
                if mods.alt {
                    assert_eq!(preview.center(), anchor);
                } else {
                    assert_eq!(preview.end(), anchor);
                }
                canvas.pointer_with(end, primary, false, mods);
                canvas.drain().await?;
                assert_eq!(canvas.editor.doc.selected().unwrap().bounds, preview);
                assert_eq!(
                    canvas.editor.doc.drawing().elements[1].bounds.center(),
                    preview.center()
                );
                canvas.key(Key::Z, Modifiers::COMMAND);
                canvas.drain().await?;
                assert_eq!(canvas.editor.doc.selected().unwrap().bounds, original);
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn dragging_a_side_keeps_the_other_axis_and_opposite_side_fixed() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(120., 220.), pos2(310., 330.), PointerButton::Primary);
            let before = canvas.editor.doc.selected().unwrap().bounds;
            let edge = screen(&canvas, [before.end()[0], before.y + before.height * 0.3]);
            canvas.drag(edge, edge + vec2(42., 18.), PointerButton::Primary);
            let after = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!(
                (after.x, after.y, after.height),
                (before.x, before.y, before.height)
            );
            assert!(after.width > before.width);
            canvas.drain().await?;
            Ok(())
        })
        .await
}

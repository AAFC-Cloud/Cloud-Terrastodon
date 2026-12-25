use super::*;
use crate::canvas::canvas_dialog::CanvasDialog;
use crate::canvas::canvas_gesture::CanvasGesture;
use eframe::egui::Color32;
use eframe::egui::Shape;

fn screen(canvas: &Drawing, at: [f64; 2]) -> Pos2 {
    let [x, y] = canvas.editor.doc.viewport.screen(at);
    canvas.area.min + vec2(x as f32, y as f32)
}

#[tokio::test]
async fn selection_shortcuts_cannot_redirect_a_live_move_or_resize() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let primary = PointerButton::Primary;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(130., 250.), pos2(290., 350.), primary);
            let other = canvas.editor.doc.selected().unwrap().clone();
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(600., 250.), pos2(760., 350.), primary);
            let original = canvas.editor.doc.selected().unwrap().clone();
            for (start, end) in [
                (pos2(680., 300.), pos2(700., 330.)),
                (pos2(780., 380.), pos2(805., 395.)),
            ] {
                canvas.pointer(start, primary, true);
                canvas.frame(vec![Event::PointerMoved(end)]);
                let doc = &canvas.editor.doc;
                let gesture = canvas.editor.gesture.as_ref().unwrap();
                let preview = gesture.preview(doc, doc.selected().unwrap()).unwrap();
                assert_ne!(preview.bounds, doc.selected().unwrap().bounds);
                canvas.key(Key::A, Modifiers::COMMAND);
                canvas.key(Key::Delete, Modifiers::NONE);
                canvas.pointer(end, primary, false);
                let doc = &canvas.editor.doc;
                assert_eq!(doc.selected(), Some(&preview));
                assert_eq!(doc.drawing().element(&other.id), Some(&other));
            }
            let moved = canvas.editor.doc.selected().unwrap();
            assert_eq!(moved.id, original.id);
            assert_eq!(moved.bounds.width, original.bounds.width + 25.);
            assert_eq!(moved.bounds.height, original.bounds.height + 15.);
            canvas.drain().await?;
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn changing_selection_cancels_a_live_point_edit() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            for y in [90., -90.] {
                canvas.editor.act(CanvasAction::Path {
                    kind: CanvasElementKind::Line,
                    points: vec![[-180., y], [0., y], [180., y]],
                    curved: false,
                    bind: false,
                });
            }
            canvas.frame(vec![]);
            canvas.drain().await?;
            let lines = canvas.editor.doc.drawing().elements.clone();
            let head = canvas.editor.summary.revision.number;
            let primary = PointerButton::Primary;
            for (start, from, to) in [([-90., -90.], 1, 0), ([0., 90.], 0, 1)] {
                assert_eq!(canvas.editor.doc.selected(), Some(&lines[from]));
                let press = screen(&canvas, start);
                let target = press + vec2(0., 67.);
                canvas.pointer(press, primary, true);
                canvas.frame(vec![Event::PointerMoved(target)]);
                assert!(matches!(
                    canvas.editor.gesture,
                    Some(
                        CanvasGesture::Vertex { at: Some(_), .. }
                            | CanvasGesture::Bend { at: Some(_), .. }
                    )
                ));
                canvas.editor.act(CanvasAction::Select {
                    ids: vec![lines[to].id.clone()],
                });
                canvas.pointer(target, primary, false);
                assert_eq!(canvas.editor.doc.selected(), Some(&lines[to]));
                assert_eq!(canvas.editor.doc.drawing().elements, lines);
            }
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, head);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn a_multi_click_loop_moves_with_its_box_before_and_after_release() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let primary = PointerButton::Primary;
            canvas.key(Key::R, Modifiers::NONE);
            canvas.drag(pos2(200., 300.), pos2(360., 400.), primary);
            let owner = canvas.editor.doc.selected().unwrap().id.clone();
            canvas.key(Key::A, Modifiers::NONE);
            canvas.key(Key::A, Modifiers::NONE);
            for [x, y] in [
                [360., 350.],
                [470., 350.],
                [470., 190.],
                [280., 190.],
                [280., 300.],
            ] {
                canvas.click(pos2(x, y));
            }
            canvas.key(Key::Enter, Modifiers::NONE);
            let arrow = canvas.editor.doc.selected().unwrap().clone();
            assert!(arrow.rounded && arrow.points.len() == 5);
            assert!(
                arrow
                    .bindings
                    .iter()
                    .all(|b| b.as_ref().unwrap().element_id == owner)
            );
            let start = pos2(240., 360.);
            let end = start + vec2(120., 75.);
            canvas.pointer(start, primary, true);
            canvas.frame(vec![Event::PointerMoved(end)]);
            let gesture = canvas.editor.gesture.as_ref().unwrap();
            let preview = gesture.preview(&canvas.editor.doc, &arrow).unwrap();
            assert_eq!(preview.bounds, arrow.bounds.translated([120., 75.]));
            canvas.pointer(end, primary, false);
            assert_eq!(
                canvas.editor.doc.drawing().element(&arrow.id),
                Some(&preview)
            );
            canvas.drain().await?;
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().element(&arrow.id), Some(&arrow));
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn midpoint_drag_previews_a_bound_label_and_commits_one_reversible_bend() -> Result<()> {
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
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![Event::Text("Deliver".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            canvas.drain().await?;
            let original = canvas.editor.doc.selected().unwrap().clone();
            let revision = canvas.editor.summary.revision.number;
            assert_eq!(original.points.len(), 2);
            assert!(original.bindings.iter().all(Option::is_some));
            let mid = screen(&canvas, original.bounds.center());
            let target = mid + vec2(0., 97.);
            let handle = |output: &FullOutput| {
                output.shapes.iter().find_map(|part| {
                    if let Shape::Circle(circle) = &part.shape
                        && circle.center.distance(mid) < 0.5
                    {
                        return Some(circle.fill);
                    }
                    None
                })
            };
            assert_eq!(
                handle(&canvas.frame(vec![Event::PointerMoved(target)])),
                None
            );
            assert_eq!(
                handle(&canvas.frame(vec![Event::PointerMoved(mid)])),
                Some(Color32::TRANSPARENT)
            );
            canvas.drag(mid, mid + vec2(4., 3.), primary);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision);
            assert_eq!(canvas.editor.doc.selected(), Some(&original));
            canvas.time += 0.7;
            canvas.pointer(mid, primary, true);
            let drag = canvas.frame(vec![Event::PointerMoved(target)]);
            // The active handle stays visible through a label without
            // painting a solid disk over the text.
            assert!(drag.shapes.iter().any(|part| {
                matches!(&part.shape, Shape::Circle(c) if c.center.distance(target) < 0.5
                    && c.fill == Color32::TRANSPARENT && c.stroke.width > 2.)
            }));
            let doc = &canvas.editor.doc;
            let gesture = canvas.editor.gesture.as_ref().unwrap();
            let label = doc.drawing().label_for(&original.id).unwrap();
            let preview = gesture.preview(doc, label).unwrap();
            assert_ne!(preview.bounds, label.bounds);
            assert_eq!(doc.selected(), Some(&original));
            canvas.pointer(target, primary, false);
            canvas.drain().await?;
            let doc = &canvas.editor.doc;
            let bent = doc.selected().unwrap().clone();
            assert_eq!(bent.points.len(), 3);
            assert_eq!(bent.points[0], original.points[0]);
            assert_eq!(bent.points[2], original.points[1]);
            assert_eq!(bent.bindings, original.bindings);
            assert_eq!(doc.drawing().label_for(&original.id), Some(&preview));
            assert_eq!(canvas.editor.summary.revision.number, revision + 1);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.drawing().element(&original.id),
                Some(&original)
            );
            canvas.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.drawing().element(&original.id),
                Some(&bent)
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn point_selection_nudges_and_deletes_only_the_clicked_bend() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.act(CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points: vec![[-180., 0.], [30., -110.], [200., 10.]],
                curved: true,
                bind: false,
            });
            canvas.frame(vec![]);
            canvas.drain().await?;
            let arrow = canvas.editor.doc.selected().unwrap().clone();
            let mid = screen(&canvas, arrow.bend_handles(0.).nth(1).unwrap().1);
            let target = mid + vec2(30., 72.);
            let primary = PointerButton::Primary;
            canvas.drag(mid, target, primary);
            let bent = canvas.editor.doc.selected().unwrap().clone();
            assert_eq!(bent.points.len(), 4);
            assert_eq!(bent.points[1], arrow.points[1]);
            assert!(bent.rounded);
            canvas.time += 0.7;
            // Click at the edge of the hit target. Pressing off-center
            // must select the bend without moving it to the pointer.
            canvas.click(target + vec2(4., 0.));
            assert_eq!(canvas.editor.doc.selected(), Some(&bent));
            assert_eq!(canvas.editor.active_bend(), Some((2, bent.points[2])));
            canvas.key(Key::ArrowRight, Modifiers::SHIFT);
            canvas.key(Key::ArrowDown, Modifiers::NONE);
            let [x, y] = bent.points[2];
            assert_eq!(
                canvas.editor.doc.selected().unwrap().points[2],
                [x + 10., y + 1.]
            );
            canvas.key(Key::Delete, Modifiers::NONE);
            assert_eq!(canvas.editor.active_bend(), None);
            assert_eq!(canvas.editor.doc.selected(), Some(&arrow));
            canvas.time += 0.7;
            let point = screen(&canvas, arrow.points[1]);
            canvas.click(point);
            canvas.key(Key::Escape, Modifiers::NONE);
            assert_eq!(canvas.editor.active_bend(), None);
            assert_eq!(canvas.editor.doc.selected(), Some(&arrow));
            canvas.drain().await?;
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn zoom_reveals_a_short_segment_and_cancel_preserves_the_path() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.act(CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points: vec![[-15., 0.], [15., 0.]],
                curved: false,
                bind: false,
            });
            canvas.frame(vec![]);
            canvas.drain().await?;
            let arrow = canvas.editor.doc.selected().unwrap().clone();
            let primary = PointerButton::Primary;
            let mid = screen(&canvas, [0., 0.]);
            canvas.pointer(mid, primary, true);
            assert!(matches!(
                &canvas.editor.gesture,
                Some(CanvasGesture::Move { .. })
            ));
            canvas.pointer(mid, primary, false);
            canvas.editor.zoom(2., None);
            canvas.frame(vec![]);
            let mid = screen(&canvas, [0., 0.]);
            let target = mid + vec2(0., 32.);
            canvas.pointer(mid, primary, true);
            canvas.frame(vec![Event::PointerMoved(target)]);
            assert!(matches!(
                &canvas.editor.gesture,
                Some(CanvasGesture::Bend { at: Some(_), .. })
            ));
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.pointer(target, primary, false);
            assert_eq!(canvas.editor.doc.selected(), Some(&arrow));
            canvas.time += 0.7;
            canvas.pointer(mid, primary, true);
            canvas.frame(vec![Event::PointerMoved(target)]);
            canvas.pointer(mid + vec2(1., 0.), primary, false);
            assert_eq!(canvas.editor.doc.selected(), Some(&arrow));
            canvas.time += 0.7;
            canvas.click(mid);
            canvas.click(mid);
            assert!(matches!(
                &canvas.editor.dialog,
                Some(CanvasDialog::Label { .. })
            ));
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.frame(vec![]);
            canvas.drag(mid, target, primary);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().points,
                [[-15., 0.], [0., 16.], [15., 0.]]
            );
            canvas.drain().await?;
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

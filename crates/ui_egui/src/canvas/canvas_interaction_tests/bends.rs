use super::*;
use crate::canvas::canvas_dialog::CanvasDialog;
use crate::canvas::canvas_gesture::CanvasGesture;

fn screen(canvas: &Drawing, at: [f64; 2]) -> Pos2 {
    let [x, y] = canvas.editor.doc.viewport.screen(at);
    canvas.area.min + vec2(x as f32, y as f32)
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
                    if let eframe::egui::Shape::Circle(circle) = &part.shape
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
                Some(eframe::egui::Color32::TRANSPARENT)
            );
            canvas.drag(mid, mid + vec2(4., 3.), primary);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision);
            assert_eq!(canvas.editor.doc.selected(), Some(&original));
            canvas.time += 0.7;
            canvas.pointer(mid, primary, true);
            canvas.frame(vec![Event::PointerMoved(target)]);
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
            assert_eq!(canvas.editor.bend, Some(2));
            canvas.key(Key::ArrowRight, Modifiers::SHIFT);
            canvas.key(Key::ArrowDown, Modifiers::NONE);
            let [x, y] = bent.points[2];
            assert_eq!(
                canvas.editor.doc.selected().unwrap().points[2],
                [x + 10., y + 1.]
            );
            canvas.key(Key::Delete, Modifiers::NONE);
            assert_eq!(canvas.editor.bend, None);
            assert_eq!(canvas.editor.doc.selected(), Some(&arrow));
            canvas.time += 0.7;
            let point = screen(&canvas, arrow.points[1]);
            canvas.click(point);
            canvas.key(Key::Escape, Modifiers::NONE);
            assert_eq!(canvas.editor.bend, None);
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

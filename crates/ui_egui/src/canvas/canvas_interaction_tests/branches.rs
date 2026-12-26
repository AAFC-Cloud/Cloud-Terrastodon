use super::super::canvas_gesture::CanvasGesture;
use super::super::canvas_shortcut::CanvasShortcut;
use super::*;
use cloud_terrastodon_excalidraw::CanvasBranchDirection;
use eframe::egui::Shape;

fn held(canvas: &mut Drawing, key: Key) -> FullOutput {
    let modifiers = Modifiers::COMMAND | Modifiers::CTRL;
    canvas.frame_with(
        [true, false]
            .into_iter()
            .map(|pressed| Event::Key {
                key,
                pressed,
                modifiers,
                physical_key: Some(key),
                repeat: false,
            })
            .collect(),
        modifiers,
    )
}

fn draw_box(canvas: &mut Drawing) {
    canvas.key(Key::R, Modifiers::NONE);
    canvas.drag(pos2(300., 211.), pos2(440., 271.), PointerButton::Primary);
}

#[tokio::test]
async fn branch_preview_commits_once_on_modifier_release() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            draw_box(&mut canvas);
            canvas.drain().await?;
            let original = canvas.editor.doc.clone();
            let revision = canvas.editor.summary.revision.clone();
            held(&mut canvas, Key::ArrowRight);
            held(&mut canvas, Key::ArrowDown);
            held(&mut canvas, Key::ArrowDown);
            let output = canvas.frame_with(Vec::new(), Modifiers::COMMAND | Modifiers::CTRL);
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, Shape::Text(t) if t.galley.text() == "2 children")
            }));
            let Some(CanvasGesture::Branch {
                direction,
                count,
                preview,
            }) = &canvas.editor.gesture
            else {
                panic!("Missing branch preview")
            };
            assert_eq!(*direction, CanvasBranchDirection::Down);
            assert_eq!(count.get(), 2);
            assert_eq!(preview.drawing().elements.len(), 5);
            let child = preview.selected().unwrap().bounds;
            let view = preview.viewport;
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&original));
            assert_eq!(canvas.editor.doc.viewport, original.viewport);
            assert_eq!(canvas.editor.doc.selection, original.selection);
            assert_eq!(canvas.editor.summary.revision, revision);

            canvas.frame(Vec::new());
            canvas.drain().await?;
            assert!(canvas.editor.gesture.is_none());
            assert_eq!(canvas.editor.summary.revision.number, revision.number + 1);
            assert_eq!(
                canvas.editor.summary.revision.change,
                "Add flowchart branch"
            );
            assert_eq!(canvas.editor.doc.viewport, view);
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, child);
            let after = canvas.editor.doc.clone();
            assert_eq!(after.drawing().elements.len(), 5);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&original));
            canvas.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&after));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn branch_release_before_a_second_command_in_one_frame_starts_a_new_generation() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            draw_box(&mut canvas);
            canvas.drain().await?;
            let original = canvas.editor.doc.selected().unwrap().bounds;
            held(&mut canvas, Key::ArrowDown);
            let modifiers = Modifiers::COMMAND | Modifiers::CTRL;
            canvas.frame_with(
                vec![
                    Event::ModifiersChanged(Modifiers::NONE),
                    Event::ModifiersChanged(modifiers),
                    Event::Key {
                        key: Key::ArrowRight,
                        physical_key: Some(Key::ArrowRight),
                        pressed: true,
                        repeat: false,
                        modifiers,
                    },
                ],
                modifiers,
            );
            let first = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!(first.x, original.x);
            assert!(first.y > original.end()[1]);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let second = canvas.editor.doc.selected().unwrap().bounds;
            assert!(second.x > first.end()[0]);
            assert_eq!(second.y, first.y);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn holding_the_arrow_does_not_grow_extra_children_or_nudge_multiple_shapes() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            draw_box(&mut canvas);
            canvas.drain().await?;
            let modifiers = Modifiers::COMMAND | Modifiers::CTRL;
            let arrow = |pressed| Event::Key {
                key: Key::ArrowRight,
                physical_key: Some(Key::ArrowRight),
                pressed,
                modifiers,
                repeat: false,
            };
            // egui derives the repeat flag from a second key down.
            canvas.frame_with(vec![arrow(true)], modifiers);
            canvas.frame_with(vec![arrow(true), arrow(false)], modifiers);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 3);
            canvas.key(Key::A, Modifiers::COMMAND);
            let before = canvas.editor.doc.clone();
            held(&mut canvas, Key::ArrowUp);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&before));
            assert_eq!(canvas.editor.doc.selection, before.selection);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn branch_escape_focus_loss_and_departure_cancel_the_preview() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            held(&mut canvas, Key::ArrowUp);
            assert!(canvas.editor.gesture.is_none());
            draw_box(&mut canvas);
            canvas.drain().await?;
            let original = canvas.editor.doc.clone();
            let revision = canvas.editor.summary.revision.clone();
            held(&mut canvas, Key::ArrowUp);
            assert!(canvas.editor.gesture.is_some());
            held(&mut canvas, Key::Escape);
            assert!(canvas.editor.gesture.is_none());
            canvas.frame(Vec::new());
            held(&mut canvas, Key::ArrowRight);
            assert!(canvas.editor.gesture.is_some());
            assert!(!canvas.editor.finish_gesture_pass());
            assert!(canvas.editor.finish_gesture_pass());
            canvas.frame(Vec::new());
            held(&mut canvas, Key::ArrowLeft);
            assert!(canvas.editor.gesture.is_some());
            canvas.frame(vec![Event::WindowFocused(false)]);
            assert!(canvas.editor.gesture.is_none());
            canvas.frame(Vec::new());
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision, revision);
            assert!(canvas.editor.doc.same_content(&original));
            assert_eq!(canvas.editor.doc.viewport, original.viewport);
            assert_eq!(canvas.editor.doc.selection, original.selection);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn branch_menu_and_shortcut_guide_are_available_on_a_selected_shape() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            draw_box(&mut canvas);
            canvas.drain().await?;
            let parent = canvas.editor.doc.selected().unwrap().bounds;
            let more = canvas.menu_position("More");
            canvas.click(more);
            let branch = canvas.menu_position("Add branch");
            for _ in 0..6 {
                canvas.frame(vec![Event::PointerMoved(branch)]);
            }
            let below = canvas.menu_position("Below");
            canvas.click(below);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.summary.revision.change,
                "Add flowchart branch"
            );
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 3);
            assert!(canvas.editor.doc.selected().unwrap().bounds.y > parent.end()[1]);
            let shortcuts = CanvasShortcut::search("branch");
            assert!(
                shortcuts
                    .iter()
                    .any(|row| row.keys == format!("{}+Arrow", CanvasShortcut::command_name()))
            );
            assert!(shortcuts.iter().any(|row| row.keys.contains("repeat")));
            Ok(())
        })
        .await
}

use super::*;

#[tokio::test]
async fn spacing_shortcuts_and_menu_use_the_same_document_operation() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            // These gestures use the right side of the canvas under the floating Style panel.
            canvas.editor.style_hidden = true;
            canvas.size = vec2(650., 530.);
            canvas.frame(Vec::new());
            for (from, to) in [
                (pos2(75., 171.), pos2(135., 211.)),
                (pos2(200., 242.), pos2(272., 294.)),
                (pos2(454., 371.), pos2(540., 433.)),
            ] {
                canvas.key(Key::R, Modifiers::NONE);
                canvas.drag(from, to, PointerButton::Primary);
            }
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.drain().await?;
            let before = canvas.editor.doc.clone();
            assert!(before.can_distribute());
            // Do not eat the shell shortcut or turn modified paste into a layout action.
            for key in [Key::V, Key::H] {
                canvas.key(key, Modifiers::ALT | Modifiers::COMMAND);
                assert!(canvas.editor.doc.same_content(&before));
                assert!(!canvas.editor.busy);
            }
            for key in [Key::V, Key::H] {
                canvas.key(key, Modifiers::ALT);
                canvas.drain().await?;
                let after = canvas.editor.doc.clone();
                let items = &after.drawing().elements;
                let (a, b, c) = (items[0].bounds, items[1].bounds, items[2].bounds);
                if key == Key::H {
                    assert_eq!(b.x - a.end()[0], c.x - b.end()[0]);
                    assert_eq!(b.y, before.drawing().elements[1].bounds.y);
                } else {
                    assert_eq!(b.y - a.end()[1], c.y - b.end()[1]);
                    assert_eq!(b.x, before.drawing().elements[1].bounds.x);
                }
                assert_eq!(canvas.editor.summary.revision.change, "Distribute");
                assert_eq!(after.selection, before.selection);
                let placed = canvas.editor.summary.revision.clone();
                canvas.key(key, Modifiers::ALT);
                canvas.drain().await?;
                assert_eq!(canvas.editor.summary.revision, placed);
                canvas.key(Key::Z, Modifiers::COMMAND);
                canvas.drain().await?;
                assert!(canvas.editor.doc.same_content(&before));
            }
            let more = canvas.menu_position("More");
            canvas.click(more);
            let align = canvas.menu_position("Align");
            for _ in 0..6 {
                canvas.frame(vec![Event::PointerMoved(align)]);
            }
            let distribute = canvas.menu_position("Distribute horizontally");
            canvas.click(distribute);
            canvas.drain().await?;
            let items = &canvas.editor.doc.drawing().elements;
            let (a, b, c) = (items[0].bounds, items[1].bounds, items[2].bounds);
            assert_eq!(b.x - a.end()[0], c.x - b.end()[0]);
            assert_eq!(b.y, before.drawing().elements[1].bounds.y);
            canvas.frame(Vec::new());
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&before));
            canvas.key(Key::Y, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().elements[1].bounds, b);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn shortcut_and_menu_alignment_share_geometry_and_history() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.size = vec2(650., 530.);
            canvas.frame(Vec::new());
            for (from, to) in [
                (pos2(94., 186.), pos2(236., 254.)),
                (pos2(362., 277.), pos2(453., 389.)),
            ] {
                canvas.key(Key::R, Modifiers::NONE);
                canvas.drag(from, to, PointerButton::Primary);
            }
            // No eligible layout selection. A command chord must never
            // fall through to a 10-unit nudge.
            let single = canvas.editor.doc.clone();
            assert!(!single.can_align());
            for key in [
                Key::ArrowLeft,
                Key::ArrowDown,
                Key::ArrowUp,
                Key::ArrowRight,
            ] {
                canvas.key(key, Modifiers::COMMAND | Modifiers::SHIFT);
                assert!(canvas.editor.doc.same_content(&single));
            }
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.drain().await?;
            let before = canvas.editor.doc.clone();
            assert!(before.can_align());
            for key in [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
            ] {
                canvas.key(key, Modifiers::SHIFT | Modifiers::COMMAND);
                canvas.drain().await?;
                let items = &canvas.editor.doc.drawing().elements;
                let a = items[0].bounds;
                let b = items[1].bounds;
                match key {
                    Key::ArrowUp => assert_eq!(a.y, b.y),
                    Key::ArrowDown => assert_eq!(a.end()[1], b.end()[1]),
                    Key::ArrowLeft => assert_eq!(a.x, b.x),
                    Key::ArrowRight => assert_eq!(a.end()[0], b.end()[0]),
                    _ => unreachable!(),
                }
                assert_eq!(canvas.editor.summary.revision.change, "Align");
                assert_eq!(canvas.editor.doc.selection, before.selection);
                canvas.key(Key::Z, Modifiers::COMMAND);
                canvas.drain().await?;
                assert!(canvas.editor.doc.same_content(&before));
            }

            // A modified shortcut must never fall through to a ten-point nudge.
            canvas.key(
                Key::ArrowDown,
                Modifiers::SHIFT | Modifiers::COMMAND | Modifiers::ALT,
            );
            assert!(canvas.editor.doc.same_content(&before));
            let more = canvas.menu_position("More");
            canvas.click(more);
            let align = canvas.menu_position("Align");
            for _ in 0..6 {
                canvas.frame(vec![Event::PointerMoved(align)]);
            }
            let center = canvas.menu_position("Center horizontally");
            canvas.click(center);
            canvas.drain().await?;
            let after = canvas.editor.doc.clone();
            let items = &after.drawing().elements;
            assert_eq!(items[0].bounds.center()[0], items[1].bounds.center()[0]);
            assert_eq!(items[0].bounds.y, before.drawing().elements[0].bounds.y);
            canvas.frame(Vec::new());
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&before));
            canvas.key(Key::Y, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(canvas.editor.doc.same_content(&after));
            Ok(())
        })
        .await
}

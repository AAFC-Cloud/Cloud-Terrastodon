use super::*;
use crate::canvas::CanvasAddress;
use crate::canvas::CanvasLibrary;
use crate::canvas::CanvasView;
use crate::canvas::canvas_session::CanvasSession;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use eframe::egui::Shape;

#[tokio::test]
async fn find_cycles_from_the_visible_match_and_keeps_focus_out_of_the_drawing() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            for size in [vec2(900., 640.), vec2(300., 420.)] {
                let temp = tempfile::tempdir()?;
                let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
                canvas.size = size;
                canvas.editor.actions(&[
                    CanvasAction::Text {
                        at: [-4000., -5000.],
                        text: "Plan north".into(),
                    },
                    CanvasAction::Text {
                        at: [0., 0.],
                        text: "Plan here".into(),
                    },
                    CanvasAction::Text {
                        at: [2000., 6000.],
                        text: "PLAN south".into(),
                    },
                ]);
                canvas.frame(Vec::new());
                canvas.drain().await?;
                let before = canvas.editor.doc.clone();
                let revision = canvas.editor.summary.revision.number;
                let matches = before.find_text("plan");
                let command = Modifiers::CTRL | Modifiers::COMMAND;
                canvas.key(Key::F, command);
                let result = canvas.frame(vec![Event::Text("plan".into())]);
                assert!(canvas.editor.find.open);
                let here = matches[1].bounds;
                let [x, y] = canvas.editor.doc.viewport.screen(here.center());
                let point = canvas.area.min + vec2(x as f32, y as f32);
                assert!(result.shapes.iter().any(|part| {
                    let Shape::Rect(outline) = &part.shape else {
                        return false;
                    };
                    outline.rect.contains(point)
                        && outline.rect.width() >= here.width as f32
                        && outline.rect.width() < canvas.area.width()
                        && outline.stroke.width > 0.
                }));
                canvas.menu_position("2 / 3");
                assert_eq!(canvas.editor.doc.viewport.center, before.viewport.center);
                for (key, modifier, index) in [
                    (Key::Enter, Modifiers::NONE, 2),
                    (Key::ArrowDown, Modifiers::NONE, 0),
                    (Key::ArrowUp, Modifiers::NONE, 2),
                    (Key::Enter, Modifiers::SHIFT, 1),
                ] {
                    canvas.key(key, modifier);
                    assert_eq!(
                        canvas.editor.doc.viewport.center,
                        matches[index].bounds.center()
                    );
                }
                let next = canvas.menu_position("↓");
                canvas.click(next);
                assert_eq!(
                    canvas.editor.doc.viewport.center,
                    matches[2].bounds.center()
                );
                canvas.key(Key::A, command);
                canvas.frame(vec![Event::Paste("missing".into())]);
                assert_eq!(canvas.editor.find.query, "missing");
                canvas.menu_position("No matches");
                canvas.key(Key::F, command);
                canvas.frame(vec![Event::Text("north".into())]);
                assert_eq!(canvas.editor.find.query, "north");
                assert_eq!(
                    canvas.editor.doc.viewport.center,
                    matches[0].bounds.center()
                );
                canvas.key(Key::Escape, Modifiers::NONE);
                assert!(!canvas.editor.find.open);
                assert_eq!(canvas.editor.doc.selection, before.selection);
                assert!(before.same_content(&canvas.editor.doc));
                canvas.frame(Vec::new());
                canvas.key(Key::R, Modifiers::NONE);
                assert_eq!(
                    canvas.editor.tool,
                    CanvasTool::Draw(CanvasElementKind::Rectangle)
                );
                canvas.editor.flush_view(&canvas.worker);
                canvas.drain().await?;
                assert_eq!(canvas.editor.summary.revision.number, revision);
                assert_eq!(canvas.editor.summary.viewport, canvas.editor.doc.viewport);
                canvas.worker.tracker.finish(&scope).await?;
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn find_buttons_keep_keyboard_navigation_until_the_user_leaves_the_bar() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.actions(&[
                CanvasAction::Text {
                    at: [0., 0.],
                    text: "Data alpha".into(),
                },
                CanvasAction::Text {
                    at: [3000., 2000.],
                    text: "Data beta".into(),
                },
                CanvasAction::Text {
                    at: [6000., 4000.],
                    text: "Data gamma".into(),
                },
            ]);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let before = canvas.editor.doc.clone();
            let command = Modifiers::CTRL | Modifiers::COMMAND;
            canvas.key(Key::F, command);
            canvas.frame(vec![Event::Text("data".into())]);
            let field = canvas.worker.ctx.memory(|m| m.focused()).unwrap();
            let tab = |canvas: &mut Drawing| {
                canvas.key(Key::Tab, Modifiers::NONE);
                let button = canvas.worker.ctx.memory(|m| m.focused()).unwrap();
                assert_ne!(button, field);
                button
            };
            let previous = tab(&mut canvas);
            canvas.key(Key::ArrowDown, Modifiers::NONE);
            let hits = before.find_text("data");
            assert_eq!(canvas.editor.doc.viewport.center, hits[1].bounds.center());
            // Activate Previous repeatedly without returning to the input.
            for (key, which) in [
                (Key::Enter, 0),
                (Key::Enter, 2),
                (Key::Space, 1),
                (Key::Space, 0),
            ] {
                canvas.key(key, Modifiers::NONE);
                assert_eq!(
                    canvas.editor.doc.viewport.center,
                    hits[which].bounds.center()
                );
                assert_eq!(canvas.worker.ctx.memory(|m| m.focused()), Some(previous));
                assert_eq!(canvas.editor.find.query, "data");
            }
            let next = tab(&mut canvas);
            assert_ne!(previous, next);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert_eq!(canvas.editor.doc.viewport.center, hits[1].bounds.center());
            canvas.key(Key::Enter, Modifiers::SHIFT);
            assert_eq!(canvas.editor.doc.viewport.center, hits[0].bounds.center());
            assert_eq!(canvas.worker.ctx.memory(|m| m.focused()), Some(next));
            let close = tab(&mut canvas);
            assert!(![previous, next].contains(&close));
            canvas.key(Key::Space, Modifiers::NONE);
            assert!(!canvas.editor.find.open);
            canvas.frame(Vec::new());
            canvas.key(Key::F, command);
            canvas.frame(Vec::new());
            tab(&mut canvas);
            canvas.key(Key::F, command);
            canvas.frame(vec![Event::Text("alpha".into())]);
            assert_eq!(canvas.editor.find.query, "alpha");
            tab(&mut canvas);
            canvas.key(Key::Escape, Modifiers::NONE);
            assert!(!canvas.editor.find.open);
            assert_eq!(before.selection, canvas.editor.doc.selection);
            assert!(before.same_content(&canvas.editor.doc));
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn search_tracks_an_edit_and_undo_then_reopens_with_a_pinned_cli_address() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.act(CanvasAction::Text {
                at: [40., 40.],
                text: "Ready to review".into(),
            });
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let more = canvas.menu_position("More");
            canvas.click(more);
            let find = canvas.menu_position("Find in drawing");
            canvas.click(find);
            assert!(canvas.editor.find.open);
            canvas.frame(vec![Event::Text("to review".into())]);
            assert_eq!(canvas.editor.find.query, "to review");
            canvas.menu_position("1 / 1");
            canvas.editor.act(CanvasAction::SetText {
                text: "Revised".into(),
            });
            canvas.frame(Vec::new());
            canvas.drain().await?;
            canvas.menu_position("No matches");
            canvas.editor.history_action(CanvasHistoryAction::Undo);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            canvas.menu_position("1 / 1");
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let id = canvas.editor.summary.id;
            let revision = canvas.editor.summary.revision.number;
            let session = CanvasSession::take(&mut canvas.editor).unwrap();
            canvas.editor = CanvasEditor::new(canvas.worker.store.open_at(id, None)?);
            session.restore(&mut canvas.editor);
            canvas.menu_position("1 / 1");
            let mut library = CanvasLibrary::new(canvas.worker.store.clone());
            library.editors.insert(id, canvas.editor);
            assert_eq!(
                library.address(&CanvasView::Editor.target(id)),
                Some(CanvasAddress::Find {
                    id,
                    query: "to review".into(),
                    revision: Some(revision)
                })
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn opening_find_never_steals_a_path_in_progress() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::A, Modifiers::NONE);
            canvas.click(pos2(168., 170.));
            canvas.click(pos2(278., 230.));
            let points = canvas.editor.path.clone();
            canvas.key(Key::F, Modifiers::COMMAND);
            assert!(!canvas.editor.find.open);
            assert_eq!(canvas.editor.path, points);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().points, points);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

use super::*;
use crate::canvas::CanvasAddress;
use crate::canvas::CanvasLibrary;
use crate::canvas::CanvasShortcut;
use crate::canvas::CanvasView;
use crate::canvas::canvas_dialog::CanvasDialog;
use crate::canvas::canvas_file_command::CanvasFileCommand;
use eframe::egui::Shape;

#[test]
fn zoom_shortcut_accepts_the_minus_key_on_the_keyboard() {
    let display = CanvasShortcut::search("zoom out");
    assert_eq!(display.len(), 1);
    let ascii = display[0].keys.replace('−', "-");
    let chord = ascii.split_whitespace().last().unwrap();
    assert!(chord.ends_with("+-"));
    assert_eq!(CanvasShortcut::search(chord), display);
    assert_eq!(CanvasShortcut::search("zoom -"), display);
    assert_eq!(CanvasShortcut::search("zoom −"), display);
}

fn type_question_mark(canvas: &mut Drawing) {
    canvas.frame_with(
        vec![
            Event::Key {
                key: Key::Questionmark,
                pressed: true,
                physical_key: Some(Key::Slash),
                repeat: false,
                modifiers: Modifiers::SHIFT,
            },
            Event::Text("?".into()),
            Event::Key {
                key: Key::Questionmark,
                pressed: false,
                physical_key: Some(Key::Slash),
                repeat: false,
                modifiers: Modifiers::SHIFT,
            },
        ],
        Modifiers::SHIFT,
    );
}

#[tokio::test]
async fn shortcut_help_filters_actions_without_leaking_keys_into_the_editor() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            for size in [vec2(890., 650.), vec2(392., 380.)] {
                let temp = tempfile::tempdir()?;
                let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
                canvas.size = size;
                canvas.frame(Vec::new());
                canvas.key(Key::R, Modifiers::NONE);
                let before = canvas.editor.summary.clone();
                // Backends can deliver both the logical keystroke and its
                // printable character. The opening key must not filter the list.
                type_question_mark(&mut canvas);
                canvas.frame(Vec::new());
                assert!(!canvas.editor.has_draft());
                assert!(canvas.editor.drop_blocker().is_some());
                let Some(CanvasDialog::Shortcuts { query, items }) = &canvas.editor.dialog else {
                    eyre::bail!("Keyboard guide did not open");
                };
                assert!(query.is_empty());
                assert!(
                    items
                        .iter()
                        .any(|row| row.action == "Rectangle" && row.keys == "R / 2")
                );
                canvas.frame(vec![Event::Text(" CT  icON ".into())]);
                canvas.key(Key::Enter, Modifiers::NONE);
                canvas.frame(Vec::new());
                let output = canvas.frame(Vec::new());
                let visible = |name: &str| {
                    output.shapes.iter().any(|part| {
                        let Shape::Text(t) = &part.shape else {
                            return false;
                        };
                        t.galley.text() == name
                            && part
                                .clip_rect
                                .contains_rect(Rect::from_min_size(t.pos, t.galley.size()))
                    })
                };
                let expected = CanvasShortcut::search("icon");
                assert_eq!(expected.len(), 1);
                assert!(visible("Insert CT icon"));
                assert!(visible(&expected[0].keys));
                assert!(!visible("Duplicate"));
                assert!(matches!(
                    &canvas.editor.dialog,
                    Some(CanvasDialog::Shortcuts { items, .. }) if items == &expected
                ));
                canvas.key(Key::A, Modifiers::COMMAND);
                canvas.frame(vec![Event::Text("unmatched-key".into())]);
                canvas.menu_position("No matching shortcuts");
                canvas.key(Key::Escape, Modifiers::NONE);
                canvas.frame(Vec::new());
                assert!(canvas.editor.dialog.is_none());
                assert_eq!(
                    canvas.editor.tool,
                    CanvasTool::Draw(CanvasElementKind::Rectangle)
                );
                assert_eq!(canvas.editor.summary.revision, before.revision);
                canvas.key(Key::Slash, Modifiers::SHIFT);
                canvas.frame(Vec::new());
                assert!(matches!(
                    &canvas.editor.dialog,
                    Some(CanvasDialog::Shortcuts { query, .. }) if query.is_empty()
                ));
                type_question_mark(&mut canvas);
                canvas.frame(Vec::new());
                let Some(CanvasDialog::Shortcuts { query, items }) = &canvas.editor.dialog else {
                    eyre::bail!("Typing the help key closed the search");
                };
                assert_eq!(query, "?");
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].action, "Keyboard shortcuts");
                canvas.key(Key::Escape, Modifiers::NONE);
                canvas.frame(Vec::new());
                assert!(canvas.editor.dialog.is_none());
                let more = canvas.menu_position("More");
                canvas.click(more);
                let help = canvas.menu_position("Keyboard shortcuts");
                canvas.click(help);
                canvas.frame(Vec::new());
                canvas.frame(vec![Event::Text("  distribute vertical  ".into())]);
                canvas.menu_position("Distribute vertically");
                let mut library = CanvasLibrary::new(canvas.worker.store.clone());
                library.editors.insert(before.id, canvas.editor);
                assert_eq!(
                    library.address(&CanvasView::Editor.target(before.id)),
                    Some(CanvasAddress::Shortcuts(Some("distribute vertical".into())))
                );
                assert_eq!(
                    library.address(&CanvasView::History.target(before.id)),
                    Some(CanvasAddress::History(before.id))
                );
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn save_and_export_keys_open_their_formats_without_editing_or_ending_a_path() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasFormat;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let head = canvas.editor.summary.revision.number;
            let image = Modifiers::COMMAND | Modifiers::SHIFT;
            canvas.key(Key::E, image);
            assert_eq!(
                canvas.editor.file_request.take(),
                Some(CanvasFileCommand::Export(CanvasFormat::Png))
            );
            assert_eq!(canvas.editor.tool, CanvasTool::Select);
            canvas.key(Key::S, Modifiers::COMMAND);
            assert_eq!(
                canvas.editor.file_request.take(),
                Some(CanvasFileCommand::Export(CanvasFormat::Excalidraw))
            );
            for (key, mods) in [
                (Key::O, image),
                (Key::O, Modifiers::COMMAND | Modifiers::ALT),
                (Key::S, image),
                (Key::E, Modifiers::COMMAND),
                (Key::E, image | Modifiers::ALT),
            ] {
                canvas.key(key, mods);
                assert!(canvas.editor.file_request.is_none());
            }

            canvas.key(Key::A, Modifiers::NONE);
            canvas.click(pos2(190., 211.));
            canvas.click(pos2(412., 228.));
            let draft = canvas.editor.path.clone();
            assert_eq!(draft.len(), 2);
            canvas.key(Key::S, Modifiers::COMMAND);
            canvas.key(Key::E, image);
            canvas.key(Key::O, Modifiers::COMMAND);
            assert!(canvas.editor.file_request.is_none());
            assert_eq!(canvas.editor.path, draft);
            assert!(canvas.editor.doc.drawing().elements.is_empty());
            assert_eq!(canvas.editor.summary.revision.number, head);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().points, draft);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn open_focuses_the_selected_import_field_without_reading_a_path() -> Result<()> {
    use crate::portal_page::PortalPage;
    use crate::portal_tab_target::PortalTabTarget;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let id = canvas.editor.summary.id;
            let mut library = CanvasLibrary::new(canvas.worker.store.clone());
            library.import_path = "Réseau.excalidraw".into();
            canvas.key(Key::O, Modifiers::COMMAND);
            let command = canvas.editor.file_request.take().unwrap();
            let overview = PortalTabTarget::Page(PortalPage::Excalidraw);
            assert_eq!(library.file_target(id, command), overview);
            let frame = |library: &mut CanvasLibrary, owns, events| {
                let mut output = canvas.worker.ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, canvas.size)),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        assert!(library.overview(ui, &canvas.worker, owns).is_none());
                    },
                );
                output.textures_delta.clear();
            };
            frame(&mut library, false, Vec::new());
            assert!(library.focus_import);
            frame(&mut library, true, Vec::new());
            frame(&mut library, true, vec![Event::Text("Draft.canvas".into())]);
            assert_eq!(library.import_path, "Draft.canvas");
            assert_eq!(library.window_route("import")?, overview);
            assert!(library.window_route("import/secret.svg").is_err());
            frame(&mut library, true, Vec::new());
            frame(
                &mut library,
                true,
                vec![Event::Text("From route.svg".into())],
            );
            assert_eq!(library.import_path, "From route.svg");
            frame(
                &mut library,
                true,
                vec![Event::Key {
                    key: Key::O,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                }],
            );
            frame(&mut library, true, vec![Event::Text("New file.png".into())]);
            assert_eq!(library.import_path, "New file.png");
            assert!(library.job.is_none());
            assert!(library.error.is_none());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn export_menu_offers_every_format_without_writing_a_revision() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasFormat;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let head = canvas.editor.summary.clone();
            for (label, format) in [
                ("Export SVG", CanvasFormat::Svg),
                ("Export JSON Canvas", CanvasFormat::JsonCanvas),
                ("Export PNG", CanvasFormat::Png),
                ("Save Excalidraw copy", CanvasFormat::Excalidraw),
            ] {
                let more = canvas.menu_position("More");
                canvas.click(more);
                let export = canvas.menu_position("Export");
                canvas.click(export);
                let choice = canvas.menu_position(label);
                canvas.click(choice);
                assert_eq!(
                    canvas.editor.file_request.take(),
                    Some(CanvasFileCommand::Export(format))
                );
            }
            canvas.drain().await?;
            assert_eq!(
                canvas.worker.store.open(head.id)?.summary.revision.number,
                head.revision.number
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn zen_gives_space_back_and_keeps_editing_and_undo_available() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            for size in [vec2(990., 650.), vec2(392., 380.)] {
                let temp = tempfile::tempdir()?;
                let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
                canvas.size = size;
                canvas.frame(Vec::new());
                let normal = canvas.area;
                canvas.key(Key::Z, Modifiers::ALT);
                canvas.frame(Vec::new());
                let expanded = canvas.area;
                assert!(expanded.height() > normal.height());
                assert_eq!(canvas.editor.summary.revision.number, 0);
                canvas.key(Key::R, Modifiers::NONE);
                canvas.menu_position("Rectangle");
                let from = canvas.area.center();
                canvas.drag(from, from + vec2(68., 41.), PointerButton::Primary);
                canvas.drain().await?;
                assert_eq!(canvas.editor.doc.drawing().elements.len(), 1);
                canvas.key(Key::Z, Modifiers::COMMAND);
                canvas.drain().await?;
                assert!(canvas.editor.doc.drawing().elements.is_empty());
                let exit = canvas.menu_position("Exit Zen");
                assert_eq!(canvas.area, expanded);
                canvas.click(exit);
                canvas.frame(Vec::new());
                assert_eq!(canvas.area, normal);

                let more = canvas.menu_position("More");
                canvas.click(more);
                let zen = canvas.menu_position("Zen mode");
                canvas.click(zen);
                canvas.frame(Vec::new());
                assert_eq!(canvas.area, expanded);
                // Held keys should not flicker. An unbound logical Alt+Y can
                // still carry an upstream physical Z on another layout.
                let layout = |pressed, repeat| Event::Key {
                    key: Key::Y,
                    physical_key: Some(Key::Z),
                    pressed,
                    repeat,
                    modifiers: Modifiers::ALT,
                };
                canvas.frame(vec![
                    layout(true, false),
                    layout(true, true),
                    layout(false, false),
                ]);
                canvas.frame(Vec::new());
                assert_eq!(canvas.area, normal);

                // Toggling the controls is safe between vertices. No
                // surface holds the pointer until the next click.
                canvas.key(Key::A, Modifiers::NONE);
                canvas.click(from);
                canvas.click(from + vec2(74., 32.));
                let path = canvas.editor.path.clone();
                assert_eq!(path.len(), 2);
                canvas.key(Key::Z, Modifiers::ALT);
                canvas.frame(Vec::new());
                assert_eq!(canvas.area, expanded);
                let exit = canvas.menu_position("Exit Zen");
                canvas.click(exit);
                canvas.frame(Vec::new());
                assert_eq!(canvas.area, normal);
                assert_eq!(canvas.editor.path, path);
                canvas.key(Key::Enter, Modifiers::NONE);
                canvas.drain().await?;
                assert_eq!(canvas.editor.doc.selected().unwrap().points, path);
                canvas.worker.tracker.finish(&scope).await?;
            }
            let help = CanvasShortcut::search("Zen mode");
            assert_eq!(help.len(), 1);
            assert!(help[0].keys.ends_with('Z'));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn help_can_be_closed_without_finishing_a_pending_arrow() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::A, Modifiers::NONE);
            canvas.click(pos2(190., 211.));
            canvas.click(pos2(412., 228.));
            let pending = canvas.editor.path.clone();
            assert_eq!(pending.len(), 2);
            canvas.key(Key::Questionmark, Modifiers::SHIFT);
            canvas.frame(Vec::new());
            assert!(canvas.editor.has_draft());
            let close = canvas.menu_position("Close");
            canvas.click(close);
            canvas.frame(Vec::new());
            assert!(canvas.editor.dialog.is_none());
            assert_eq!(canvas.editor.path, pending);
            assert!(canvas.editor.doc.drawing().elements.is_empty());
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected().unwrap().points, pending);
            Ok(())
        })
        .await
}

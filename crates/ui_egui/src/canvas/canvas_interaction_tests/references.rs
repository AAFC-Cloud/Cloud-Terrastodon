use super::*;
use crate::canvas::canvas_dialog::CanvasDialog;

#[test]
fn portal_card_text_fits_its_world_layout_at_multiple_zooms() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasDocument;
    use cloud_terrastodon_excalidraw::CanvasViewport;
    use eframe::egui::Shape;

    let address = r#"ct excalidraw icons "kubernetes service""#;
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[CanvasAction::Reference {
        at: [0., 0.],
        address: address.parse()?,
    }])?;
    let bounds = doc.selected().unwrap().bounds;
    let mut textures = CanvasTextures::default();
    let ctx = Context::default();
    cloud_terrastodon_ui_shell::portal_typography::install(&ctx);
    for density in [1., 2.] {
        ctx.set_pixels_per_point(density);
        for zoom in [1., 0.56, 0.91, 2.] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(960., 460.));
            let view = CanvasViewport {
                center: bounds.center(),
                zoom,
                size: [960., 460.],
            };
            let mut right = 0.;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    let painter = CanvasPainter::new(ui.id(), ui.painter(), screen, view);
                    right = painter.rect(bounds).right();
                    let images = painter.scene(&doc, &mut textures, None);
                    assert!(images.issues.is_empty());
                    assert!(images.progress().is_none());
                },
            );
            output.textures_delta.clear();
            let text = output
                .shapes
                .iter()
                .find_map(|paint| match &paint.shape {
                    Shape::Text(text) if text.galley.text() == address => Some(text),
                    _ => None,
                })
                .expect("the complete address fits on a single line");
            let padding = (right - text.pos.x - text.galley.size().x) / zoom as f32;
            assert!(
                padding >= 12.,
                "Only {padding} units of right padding at {density}x, zoom {zoom}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn cancel_owns_enter_after_tabbing_away_from_a_disabled_reference_edit() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.act(CanvasAction::Reference {
                at: [-192., -43.],
                address: "ct excalidraw list".parse()?,
            });
            canvas.frame(vec![]);
            canvas.drain().await?;
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            let field = canvas.worker.ctx.memory(|m| m.focused()).unwrap();
            // The edit button is disabled for an unchanged address.
            canvas.key(Key::Tab, Modifiers::NONE);
            canvas.frame(vec![]);
            let cancel = canvas.worker.ctx.memory(|m| m.focused()).unwrap();
            assert_ne!(field, cancel);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(canvas.editor.dialog.is_none());
            assert_eq!(
                canvas.editor.doc.selected().unwrap().resource_address(),
                Some("ct excalidraw list")
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn dialog_shortcuts_respect_focus_multiline_text_and_horizontal_paste_padding() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.text([0., 0.], false);
            canvas.frame(vec![]);
            canvas.frame(vec![Event::Text("first".into())]);
            canvas.key(Key::Enter, Modifiers::SHIFT);
            canvas.frame(vec![Event::Text("second".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().text.as_deref(),
                Some("first\nsecond")
            );
            canvas.editor.dialog = Some(CanvasDialog::Reference {
                at: [0., 200.],
                address: String::new(),
                original: None,
                presentation: Default::default(),
            });
            canvas.editor.focus = true;
            canvas.frame(vec![]);
            canvas.frame(vec![Event::Paste(
                "\u{a0}ct   excalidraw icons \"two  words\"\u{2009}".into(),
            )]);
            let id = canvas.worker.ctx.memory(|m| m.focused()).unwrap();
            canvas.worker.ctx.memory_mut(|m| m.surrender_focus(id));
            canvas.frame(vec![]);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(
                canvas.editor.dialog.is_some(),
                "an unfocused field cannot submit"
            );
            canvas.worker.ctx.memory_mut(|m| m.request_focus(id));
            canvas.frame(vec![]);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            assert!(canvas.editor.dialog.is_none());
            assert_eq!(
                canvas.editor.doc.selected().unwrap().resource_address(),
                Some(r#"ct   excalidraw icons "two  words""#)
            );
            canvas.drain().await?;
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn reference_edits_are_drafts_until_confirmed_and_keep_one_undo_step() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let address = "ct excalidraw list";
            let next = format!("ct excalidraw icons {}", "resource".repeat(20));
            canvas.editor.act(CanvasAction::Reference {
                at: [-192., -43.],
                address: address.parse()?,
            });
            canvas.frame(vec![]);
            canvas.drain().await?;
            let id = canvas.editor.doc.selected().unwrap().id.clone();
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(!canvas.editor.has_draft());
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(matches!(canvas.editor.dialog, Some(CanvasDialog::Reference { .. })));
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.key(Key::Backspace, Modifiers::NONE);
            assert!(canvas.editor.has_draft());
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(canvas.editor.dialog.is_some());
            canvas.frame(vec![Event::Paste("ct list\r\nct show".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(matches!(&canvas.editor.dialog, Some(CanvasDialog::Reference { address, .. })
                if address.contains('\n')));
            canvas.key(Key::A, Modifiers::COMMAND);
            canvas.frame(vec![Event::Paste(next.clone())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            assert!(canvas.editor.dialog.is_none());
            canvas.drain().await?;
            let item = canvas.editor.doc.selected().unwrap();
            assert_eq!(item.id, id);
            assert_eq!(item.resource_address(), Some(next.as_str()));
            assert!(item.card.as_ref().unwrap().abbreviated);
            let center = canvas.area.center();
            canvas.click(center);
            canvas.click(center);
            assert!(matches!(&canvas.editor.dialog, Some(CanvasDialog::Reference { address, .. }) if address == &next));
            canvas.frame(vec![Event::Text("discard".into())]);
            assert!(canvas.editor.has_draft());
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.frame(vec![]);
            assert!(!canvas.editor.has_draft());
            assert_eq!(canvas.editor.doc.selected().unwrap().resource_address(), Some(next.as_str()));
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().element(&id).unwrap().resource_address(), Some(address));
            canvas.worker.tracker.finish(&scope).await
        }).await
}

#[tokio::test]
async fn right_click_edits_card_presentation_in_one_undo_step() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let address = "/subscriptions/00000000-0000-0000-0000-000000000001";
            canvas.editor.act(CanvasAction::Reference {
                at: [-192., -43.],
                address: address.parse()?,
            });
            canvas.frame(vec![]);
            canvas.drain().await?;
            let center = canvas.area.center();
            canvas.pointer(center, PointerButton::Secondary, true);
            canvas.pointer(center, PointerButton::Secondary, false);
            canvas.frame(vec![]);
            let Some(CanvasDialog::Reference {
                presentation,
                address: location,
                ..
            }) = &mut canvas.editor.dialog
            else {
                panic!("right-click should open the card editor");
            };
            assert_eq!(location, address);
            presentation.title = "Test subscription".into();
            presentation.subtitle = "Example subtitle".into();
            presentation.icon = Some("AzureStorageAccountIcon".parse()?);
            assert!(canvas.editor.has_draft());
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(vec![]);
            canvas.drain().await?;
            canvas.menu_position("Test subscription");
            canvas.menu_position("Example subtitle");
            assert_eq!(
                canvas.editor.doc.selected().unwrap().resource_address(),
                Some(address)
            );
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert!(
                canvas.editor.doc.drawing().elements[0]
                    .reference
                    .card_presentation
                    .is_none()
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn resource_card_shows_name_and_double_click_requests_navigation() -> Result<()> {
    use crate::portal_tab_target::PortalTabTarget;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let id =
                "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/example-group";
            canvas.editor.act(CanvasAction::Reference {
                at: [-192., -43.],
                address: id.parse()?,
            });
            canvas.frame(vec![]);
            canvas.drain().await?;
            let name = canvas.menu_position("example-group");
            canvas.click(name);
            canvas.click(name);
            let open = canvas.editor.link_request.take().unwrap();
            assert!(matches!(open.target(), PortalTabTarget::ResourceGroup(_)));
            assert!(canvas.editor.dialog.is_none());
            canvas.key(Key::Enter, Modifiers::NONE);
            assert!(canvas.editor.dialog.is_some());
            Ok(())
        })
        .await
}

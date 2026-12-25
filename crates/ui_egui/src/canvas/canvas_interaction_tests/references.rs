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
                    let issues = painter.scene(&doc, &mut textures, None);
                    assert!(issues.is_empty());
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

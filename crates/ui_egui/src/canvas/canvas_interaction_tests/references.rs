use super::*;
use crate::canvas::canvas_dialog::CanvasDialog;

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

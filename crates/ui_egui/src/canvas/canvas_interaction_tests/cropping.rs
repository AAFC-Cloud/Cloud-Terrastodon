use super::*;
use cloud_terrastodon_excalidraw::CanvasImageCrop;
use cloud_terrastodon_excalidraw::CanvasRect;

async fn screenshot(scope: &CancellationScope, store: CanvasStore) -> Result<Drawing> {
    let mut canvas = Drawing::new(scope, store)?;
    canvas.editor.paste_from(&canvas.worker, [0., 0.], || {
        CanvasRaster::from_rgba(320, 160, [45, 125, 75, 255].repeat(320 * 160))
    });
    canvas.editor.finish(&canvas.worker);
    canvas.drain().await?;
    timeout(Duration::from_secs(10), async {
        loop {
            canvas.frame(Vec::new());
            let doc = &canvas.editor.doc;
            let id = doc.selected().unwrap().file_id.as_deref().unwrap();
            let digest = doc.scene().asset(id).unwrap().digest().unwrap();
            if canvas
                .textures
                .resident(digest)
                .and_then(|level| level.original)
                .is_some()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(4)).await;
        }
    })
    .await?;
    Ok(canvas)
}

fn pixels(canvas: &Drawing) -> CanvasRect {
    CanvasImageCrop::pixels(canvas.editor.doc.selected().unwrap(), [320, 160])
}

#[tokio::test]
async fn window_crop_request_needs_a_raster_and_respects_a_drag() -> Result<()> {
    use crate::canvas::canvas_editor_route::CanvasEditorRoute;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            let original = canvas.editor.doc.clone();
            let revision = canvas.editor.summary.revision.number;
            CanvasEditorRoute::Crop.open(&mut canvas.editor)?;
            canvas.frame(Vec::new());
            assert_eq!(
                canvas.editor.crop_dimensions().as_deref(),
                Some("320 × 160 px")
            );
            let p = canvas.area.center() + vec2(160., 0.);
            canvas.pointer(p, PointerButton::Primary, true);
            assert!(CanvasEditorRoute::Crop.open(&mut canvas.editor).is_err());
            assert!(
                CanvasEditorRoute::Find("wait".into())
                    .open(&mut canvas.editor)
                    .is_err()
            );
            canvas.pointer(p, PointerButton::Primary, false);
            CanvasEditorRoute::Find("next".into()).open(&mut canvas.editor)?;
            assert!(canvas.editor.crop.is_none() && canvas.editor.find.open);
            canvas.editor.find.dismiss();
            canvas.editor.act(CanvasAction::Select { ids: vec![] });
            assert!(CanvasEditorRoute::Crop.open(&mut canvas.editor).is_err());
            assert!(canvas.editor.doc.same_content(&original));
            assert_eq!(canvas.editor.summary.revision.number, revision);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn double_click_enters_crop_and_drag_release_is_one_undoable_edit() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            let center = canvas.area.center();
            let revision = canvas.editor.summary.revision.number;
            let original = canvas.editor.doc.selected().unwrap().clone();
            canvas.click(center);
            canvas.click(center);
            canvas.frame(Vec::new());
            assert_eq!(
                canvas.editor.crop_dimensions().as_deref(),
                Some("320 × 160 px")
            );
            let primary = PointerButton::Primary;
            let left = canvas.area.center() - vec2(160., 0.);
            let to = left + vec2(80., 0.);
            canvas.pointer(left, primary, true);
            canvas.frame(vec![Event::PointerMoved(to)]);
            assert_eq!(
                canvas.editor.crop_dimensions().as_deref(),
                Some("240 × 160 px")
            );
            assert_eq!(canvas.editor.doc.selected(), Some(&original));
            assert_eq!(canvas.editor.summary.revision.number, revision);
            canvas.pointer(to, primary, false);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, revision + 1);
            let after = canvas.editor.doc.selected().unwrap().clone();
            assert_eq!(after.bounds, CanvasRect::between([-80., -80.], [160., 80.]));
            assert_eq!(after.uv, [[0.25, 0.], [1., 1.]]);
            assert!(canvas.editor.crop.is_some());
            canvas.key(Key::Escape, Modifiers::NONE);
            assert!(canvas.editor.crop.is_none());
            assert_eq!(canvas.editor.doc.selected(), Some(&after));
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected(), Some(&original));
            canvas.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.selected(), Some(&after));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn centered_crop_shift_pan_flips_and_reset_keep_the_intended_pixels() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.frame(Vec::new());
            let center = canvas.area.center();
            let right = center + vec2(160., 0.);
            let primary = PointerButton::Primary;
            let mods = Modifiers::ALT | Modifiers::SHIFT;
            canvas.pointer_with(right, primary, true, mods);
            canvas.pointer_with(right - vec2(40., 0.), primary, false, mods);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([40., 20.], [280., 140.])
            );
            let frame = canvas.editor.doc.selected().unwrap().bounds;
            assert_eq!(frame.center(), [0., 0.]);
            canvas.pointer_with(center, primary, true, Modifiers::SHIFT);
            canvas.pointer_with(center + vec2(20., -9.), primary, false, Modifiers::SHIFT);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([20., 20.], [260., 140.])
            );
            assert_eq!(canvas.editor.doc.selected().unwrap().bounds, frame);
            canvas.key(Key::H, Modifiers::SHIFT);
            canvas.key(Key::V, Modifiers::SHIFT);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().uv,
                [[0.8125, 0.875], [0.0625, 0.125]]
            );
            canvas.drag(center, center + vec2(35., 300.), primary);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([55., 40.], [295., 160.])
            );
            let reset = canvas.menu_position("Reset crop");
            canvas.click(reset);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().uv,
                [[1., 1.], [0., 0.]]
            );
            let done = canvas.menu_position("Done");
            canvas.click(done);
            canvas.drain().await?;
            assert!(canvas.editor.crop.is_none());
            let reopened = canvas.worker.store.open(canvas.editor.summary.id)?;
            assert_eq!(reopened.document.selected(), canvas.editor.doc.selected());
            Ok(())
        })
        .await
}

#[tokio::test]
async fn restore_one_mirrored_side_cancel_drag_and_click_outside() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = screenshot(&scope, CanvasStore::new(temp.path().to_owned())).await?;
            canvas.key(Key::H, Modifiers::SHIFT);
            let crop = canvas.menu_position("Crop");
            canvas.click(crop);
            canvas.frame(Vec::new());
            let center = canvas.area.center();
            let right = center + vec2(160., 0.);
            let primary = PointerButton::Primary;
            canvas.pointer_with(right, primary, true, Modifiers::ALT);
            let handle = right - vec2(40., 0.);
            canvas.pointer_with(handle, primary, false, Modifiers::ALT);
            assert_eq!(
                pixels(&canvas),
                CanvasRect::between([40., 0.], [280., 160.])
            );
            canvas.click(handle);
            canvas.click(handle);
            assert_eq!(pixels(&canvas), CanvasRect::between([0., 0.], [280., 160.]));
            let before = canvas.editor.doc.clone();
            canvas.pointer(center, primary, true);
            canvas.frame(vec![Event::PointerMoved(center - vec2(160., 0.))]);
            canvas.key(Key::Escape, Modifiers::NONE);
            assert!(canvas.editor.crop.is_some() && canvas.editor.gesture.is_none());
            canvas.pointer(center - vec2(160., 0.), primary, false);
            assert!(canvas.editor.doc.same_content(&before));
            canvas.click(center - vec2(200., 0.));
            assert!(canvas.editor.crop.is_none());
            assert_eq!(canvas.editor.doc.selection, before.selection);
            canvas.drain().await?;
            Ok(())
        })
        .await
}

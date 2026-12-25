use super::*;
use crate::canvas::canvas_texture_band::CanvasTextureBand;
use tokio::time::sleep;
use tokio::time::timeout;

/// Render two views of a single source through a forced second layout pass.
/// User textures are accounted from egui's output, independently of the cache.
fn panes(
    ctx: &Context,
    textures: &mut CanvasTextures,
    assets: &CanvasAssets,
    doc: &CanvasDocument,
) -> usize {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200., 600.));
    let mut passes = 0;
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            max_texture_side: Some(4096),
            ..Default::default()
        },
        |ui| {
            passes += 1;
            for (left, zoom) in [(0., 0.03), (600., 1.)] {
                let area = Rect::from_min_size(Pos2::new(left, 0.), vec2(600., 600.));
                let view = CanvasViewport {
                    zoom,
                    size: [600., 600.],
                    ..Default::default()
                };
                CanvasPainter::new(ui.id().with(left > 0.), ui.painter(), area, view)
                    .scene(doc, textures, None);
            }
            textures.finish_pass(ctx, assets);
            if ctx.current_pass_index() == 0 {
                ctx.request_discard("Second layout must not double the upload allowance");
            }
        },
    );
    assert_eq!(passes, 2);
    let uploaded = upload_bytes(&output);
    output.textures_delta.clear();
    black_box(ctx.tessellate(output.shapes, output.pixels_per_point));
    assert!(
        uploaded <= CanvasTextures::PER_FRAME,
        "{uploaded} bytes in one frame"
    );
    assert!(textures.bytes() <= CanvasTextures::BUDGET);
    uploaded
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_4k_detail_upload_keeps_the_preview_and_respects_the_budget_across_passes() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let image = CanvasImage::paste(&assets, &screenshot(1)?)?;
    let doc = image.place(
        &CanvasDocument::open(CanvasScene::blank()?)?,
        [0., 0.],
        Some((WIDTH as f64).try_into()?),
    )?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let mut upload_frames = 0;
    let mut submitted = 0;
    let mut preview = None;
    let mut displayed_preview_while_uploading = false;
    timeout(Duration::from_secs(30), async {
        loop {
            let bytes = panes(&ctx, &mut textures, &assets, &doc);
            if bytes != 0 {
                submitted += bytes;
                upload_frames += 1;
            }
            let key = image.digest();
            assert!(textures.error(key).is_none(), "{:?}", textures.error(key));
            if let Some(resident) = textures.resident(key) {
                if resident.size == [WIDTH, HEIGHT] {
                    assert_eq!(
                        resident.handles.len(),
                        CanvasTextureBand::split(resident.size).count()
                    );
                    assert_eq!(resident.bytes, CanvasTextureBand::bytes(resident.size));
                    if textures.settled() {
                        // The second pane is 3% of the source. Only one
                        // filtered level should be submitted for that pane.
                        assert_eq!(textures.bytes(), resident.bytes + 128 * 72 * 4);
                        assert_eq!(submitted, textures.bytes() + 512 * 288 * 4);
                        assert_eq!(textures.requests(), 3);
                        assert_eq!(textures.uploads(), 3);
                        break;
                    }
                } else {
                    let current = textures.get(key).unwrap();
                    assert_eq!(*preview.get_or_insert(current), current);
                    displayed_preview_while_uploading |= textures.bytes() > resident.bytes;
                }
            } else {
                assert!(preview.is_none(), "Preview disappeared during the upload");
            }
            sleep(Duration::from_millis(4)).await;
        }
    })
    .await?;
    assert!(displayed_preview_while_uploading);
    assert!(upload_frames >= (WIDTH * HEIGHT * 4).div_ceil(CanvasTextures::PER_FRAME));
    let reads = textures.requests();
    for _ in 0..12 {
        assert_eq!(panes(&ctx, &mut textures, &assets, &doc), 0);
    }
    assert_eq!(textures.requests(), reads);
    assert_eq!(textures.source_decodes(), 1);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn leaving_mid_upload_releases_only_the_staged_bands() -> Result<()> {
    interrupt_detail(false).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn zooming_out_mid_upload_keeps_the_preview_without_finishing_obsolete_detail() -> Result<()>
{
    interrupt_detail(true).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn zooming_past_native_resolution_never_decodes_the_same_pixels_twice() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    for (width, height) in [(1920, 1080), (512, 512), (800, 600)] {
        let raw = CanvasRaster::from_rgba(
            width,
            height,
            [160, 80, 20, 255].repeat((width * height) as usize),
        )?;
        let image = CanvasImage::paste(&assets, &raw)?;
        let doc = image.place(
            &CanvasDocument::open(CanvasScene::blank()?)?,
            [0., 0.],
            Some(f64::from(width).try_into()?),
        )?;
        let ctx = Context::default();
        let mut textures = CanvasTextures::default();
        let mut view = CanvasViewport::default();
        timeout(Duration::from_secs(15), async {
            loop {
                frame(&ctx, &mut textures, &assets, &doc, view);
                if textures.settled() {
                    break;
                }
                sleep(Duration::from_millis(3)).await;
            }
        })
        .await?;
        let key = image.digest();
        assert_eq!(
            textures.resident(key).unwrap().size,
            [width as usize, height as usize]
        );
        let handle = textures.get(key);
        let reads = textures.requests();
        let uploads = textures.uploads();
        let decodes = textures.source_decodes();
        assert_eq!(decodes, u64::from(width > 512));
        for zoom in [1.5, 2., 5., 1., 10.] {
            view.zoom = zoom;
            assert_eq!(frame(&ctx, &mut textures, &assets, &doc, view).1, 0);
            assert!(
                textures.settled(),
                "Zoom {zoom} scheduled more work at {width} × {height}"
            );
            assert_eq!(textures.get(key), handle);
            assert_eq!(textures.requests(), reads);
            assert_eq!(textures.uploads(), uploads);
            assert_eq!(textures.source_decodes(), decodes);
        }
    }
    Ok(())
}

async fn interrupt_detail(zoom_out: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let raw = CanvasRaster::from_rgba(2560, 1440, [7, 16, 210, 255].repeat(2560 * 1440))?;
    let image = CanvasImage::paste(&assets, &raw)?;
    let doc = image.place(
        &CanvasDocument::open(CanvasScene::blank()?)?,
        [0., 0.],
        Some(2560.0.try_into()?),
    )?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let mut view = CanvasViewport::default();
    let (preview, bytes) = timeout(Duration::from_secs(20), async {
        loop {
            frame(&ctx, &mut textures, &assets, &doc, view);
            if let Some(level) = textures.resident(image.digest())
                && textures.bytes() > level.bytes
            {
                break (textures.get(image.digest()), level.bytes);
            }
            sleep(Duration::from_millis(3)).await;
        }
    })
    .await?;
    if zoom_out {
        view.zoom = 0.25;
    } else {
        view.center = [40_000., 40_000.];
    }
    for _ in 0..2 {
        assert_eq!(frame(&ctx, &mut textures, &assets, &doc, view).1, 0);
    }
    assert_eq!(textures.bytes(), bytes);
    assert_eq!(textures.get(image.digest()), preview);
    if zoom_out {
        // The visible source still needs the 1024px file level. The
        // 2560px upload must stop immediately even for a visible source.
        assert!(!textures.settled());
        timeout(Duration::from_secs(8), async {
            while !textures.settled() {
                frame(&ctx, &mut textures, &assets, &doc, view);
                sleep(Duration::from_millis(4)).await;
            }
        })
        .await?;
        assert_eq!(textures.resident(image.digest()).unwrap().size, [1024, 576]);
        assert_eq!(textures.uploads(), 2);
    } else {
        assert!(textures.settled());
        assert_eq!(textures.uploads(), 1);
    }
    assert_eq!(textures.source_decodes(), 1);
    Ok(())
}

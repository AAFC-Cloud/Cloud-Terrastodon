use super::*;
use crate::canvas::canvas_texture_band::CanvasTextureBand;
use crate::canvas::canvas_texture_plan::CanvasTexturePlan;
use eyre::eyre;
use tokio::time::sleep;
use tokio::time::timeout;

/// Count egui allocations independently of the cache, including staged bands.
/// The test slides the view across the screen without changing its identity.
fn layout(
    ctx: &Context,
    textures: &mut CanvasTextures,
    assets: &CanvasAssets,
    views: &[(&CanvasDocument, f64)],
    offset: f32,
) -> usize {
    painted_layout(ctx, textures, assets, views, offset).0
}

fn painted_layout(
    ctx: &Context,
    textures: &mut CanvasTextures,
    assets: &CanvasAssets,
    views: &[(&CanvasDocument, f64)],
    offset: f32,
) -> (usize, Vec<TextureId>, usize) {
    use eframe::egui::Shape;
    use eframe::egui::epaint::Primitive;

    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 640.))),
            max_texture_side: Some(8192),
            ..Default::default()
        },
        |ui| {
            for (i, &(doc, zoom)) in views.iter().enumerate() {
                let area =
                    Rect::from_min_size(Pos2::new(offset + i as f32 * 600., 0.), vec2(600., 600.));
                let view = CanvasViewport {
                    zoom,
                    size: [600., 600.],
                    ..Default::default()
                };
                CanvasPainter::new(ui.id().with(i), ui.painter(), area, view)
                    .scene(doc, textures, None);
            }
            textures.finish_pass(ctx, assets);
        },
    );
    let uploaded = upload_bytes(&output);
    assert!(uploaded <= CanvasTextures::PER_FRAME);
    let actual = ctx
        .tex_manager()
        .read()
        .allocated()
        .filter(|(_, meta)| meta.name.starts_with("canvas-"))
        .map(|(_, meta)| meta.bytes_used())
        .sum::<usize>();
    assert_eq!(actual, textures.bytes());
    assert!(actual <= CanvasTextures::BUDGET);
    output.textures_delta.clear();
    let submitted = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Mesh(mesh) => Some(mesh.texture_id),
            _ => None,
        })
        .filter(|id| *id != TextureId::default())
        .count();
    let displayed = ctx
        .tessellate(output.shapes, output.pixels_per_point)
        .into_iter()
        .filter_map(|clipped| match clipped.primitive {
            Primitive::Mesh(mesh) if mesh.texture_id != TextureId::default() => {
                Some(mesh.texture_id)
            }
            _ => None,
        })
        .collect();
    (uploaded, displayed, submitted)
}

async fn settle(
    ctx: &Context,
    textures: &mut CanvasTextures,
    assets: &CanvasAssets,
    views: &[(&CanvasDocument, f64)],
) -> Result<()> {
    timeout(Duration::from_secs(45), async {
        loop {
            layout(ctx, textures, assets, views, 0.);
            if textures.settled() {
                break;
            }
            sleep(Duration::from_millis(4)).await;
        }
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn fitted_thumbnails_share_an_image_mesh_and_keep_the_upload_budget() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    for index in 0..64_u8 {
        let color = [index * 4, 215, 91, 255];
        let pixels = CanvasRaster::from_rgba(32, 18, color.repeat(32 * 18))?;
        let image = CanvasImage::paste(&assets, &pixels)?;
        let center = [
            (f64::from(index % 8) - 3.5) * 64.,
            (f64::from(index / 8) - 3.5) * 36.,
        ];
        doc = image.place(&doc, center, Some(32.0.try_into()?))?;
    }

    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&doc, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let reads = textures.requests();
    let (bytes, draws, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert_eq!(bytes, 0);
    assert_eq!(draws.len(), 1, "expected the fitted grid in one image mesh");
    assert_eq!(submitted, 1, "the editor built a mesh for each thumbnail");
    for x in [80., 380., 0.] {
        let (bytes, next, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, x);
        assert_eq!(bytes, 0);
        assert_eq!(next, draws);
        assert_eq!(submitted, 1);
    }
    assert_eq!(textures.requests(), reads);
    Ok(())
}

pub(in crate::canvas) fn thumbnail_grid(
    assets: &CanvasAssets,
    count: u16,
    width: u32,
    display: f64,
    height: impl Fn(u16) -> u32,
    salt: u8,
) -> Result<CanvasDocument> {
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    for i in 0..count {
        let h = height(i);
        let [a, b] = i.to_le_bytes();
        let pixels =
            CanvasRaster::from_rgba(width, h, [a, b, salt, 255].repeat((width * h) as usize))?;
        let image = CanvasImage::paste(assets, &pixels)?;
        let center = [
            (f64::from(i % 8) - 3.5) * 58.,
            (f64::from(i / 8) - f64::from(count / 16)) * 30.,
        ];
        doc = image.place(&doc, center, Some(display.try_into()?))?;
    }
    Ok(doc)
}

#[tokio::test]
async fn a_single_different_native_size_does_not_reserve_an_entire_extra_grid() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut costs = Vec::new();
    for predominantly_small in [true, false] {
        let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
        for index in 0..256_u16 {
            let small = (index == 0) != predominantly_small;
            let [w, h] = if small { [32, 32] } else { [64, 36] };
            let [r, g] = index.to_le_bytes();
            let pixels = CanvasRaster::from_rgba(w, h, [r, g, 225, 255].repeat((w * h) as usize))?;
            let image = CanvasImage::paste(&assets, &pixels)?;
            let center = [
                (f64::from(index % 16) - 7.5) * 34.,
                (f64::from(index / 16) - 7.5) * 34.,
            ];
            doc = image.place(&doc, center, Some(64.0.try_into()?))?;
        }
        let ctx = Context::default();
        let mut textures = CanvasTextures::default();
        let views = [(&doc, 1.)];
        settle(&ctx, &mut textures, &assets, &views).await?;
        let (_, meshes, _) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
        let cell = if predominantly_small {
            34 * 34
        } else {
            66 * 38
        };
        costs.push((textures.bytes(), 4 * (cell * 256 + 64 * 36), meshes.len()));
    }
    println!("CTCANVAS mixed native allocation, expected ceiling, meshes {costs:?}");
    for (actual, limit, meshes) in costs {
        assert!(actual <= limit, "{actual} bytes exceeds {limit}");
        assert!(meshes <= 2, "{meshes} meshes for two adjacent sizes");
    }
    Ok(())
}

#[tokio::test]
async fn two_overview_panes_pay_once_per_visible_row_when_one_is_already_warm() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let small = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 1)?;
    let large = thumbnail_grid(&assets, 128, 64, 64., |_| 36, 2)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let one = (&small, 1.);
    settle(&ctx, &mut textures, &assets, &[one]).await?;
    let both = [one, (&large, 1.)];
    settle(&ctx, &mut textures, &assets, &both).await?;
    let (_, meshes, _) = painted_layout(&ctx, &mut textures, &assets, &both, 0.);
    let row = 66 * 38 * 4 * 16;
    println!(
        "CTCANVAS two panes bytes={} rows={} meshes={}",
        textures.bytes(),
        textures.bytes() / row,
        meshes.len()
    );
    assert!(textures.bytes() <= row * 9);
    assert!(meshes.len() <= 3);
    Ok(())
}

#[tokio::test]
async fn enlarged_small_icons_group_by_native_pixels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let doc = thumbnail_grid(&assets, 16, 32, 64., |_| 32, 1)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&doc, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (_, draws, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert_eq!((draws.len(), submitted), (1, 1));
    assert!(textures.bytes() <= 34 * 34 * 4 * 16);
    Ok(())
}

#[tokio::test]
async fn one_square_icon_and_fifteen_screenshots_fit_in_one_row() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let doc = thumbnail_grid(&assets, 16, 64, 64., |i| if i == 3 { 64 } else { 36 }, 3)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&doc, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (_, draws, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert!(
        textures.bytes() <= 66 * 66 * 4 * 16,
        "A single square reserved another page"
    );
    assert_eq!((draws.len(), submitted), (1, 1));
    Ok(())
}

#[tokio::test]
async fn provisional_square_estimates_do_not_evict_a_warm_grid() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let grid = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 15)?;
    let detail = thumbnail_grid(&assets, 2, 256, 4096., |_| 144, 42)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&grid, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (_, first, _) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert_eq!(first.len(), 1);

    // Two new 4096 px requests look like more than 128 MiB until the
    // worker reports the source dimensions. Both native images fit.
    settle(&ctx, &mut textures, &assets, &[(&detail, 1.)]).await?;
    let reads = textures.requests();
    assert_eq!(reads, 18);
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (uploaded, restored, _) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert_eq!(textures.requests(), reads, "The grid was read twice");
    assert_eq!((uploaded, restored), (0, first));
    Ok(())
}

#[tokio::test]
async fn a_partial_thumbnail_pool_reclaims_an_idle_page_before_splitting_the_next_grid()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let small = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 52)?;
    let large = thumbnail_grid(&assets, 32, 64, 64., |_| 36, 61)?;
    let ctx = Context::default();
    let row = 16 * 66 * 38 * 4;
    let mut textures = CanvasTextures::with_thumbnail_budget(2 * row);
    settle(&ctx, &mut textures, &assets, &[(&small, 1.)]).await?;
    assert_eq!(textures.bytes(), row);
    let views = [(&large, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (uploaded, meshes, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert_eq!(textures.requests(), 48);
    assert_eq!(textures.bytes(), 2 * row);
    assert_eq!((uploaded, meshes.len(), submitted), (0, 1, 1));
    Ok(())
}

#[tokio::test]
async fn a_full_thumbnail_pool_retires_old_pages_before_committing_new_arrivals() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let first = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 45)?;
    let second = thumbnail_grid(&assets, 16, 64, 64., |_| 36, 54)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::with_thumbnail_budget(66 * 38 * 4 * 16);
    for (visit, doc) in [&first, &second, &first].into_iter().enumerate() {
        let views = [(doc, 1.)];
        settle(&ctx, &mut textures, &assets, &views).await?;
        let (_, draws, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
        assert_eq!((draws.len(), submitted), (1, 1), "visit {visit}");
        assert_eq!(textures.requests(), (visit as u64 + 1) * 16);
    }
    // No page can be freed while both drawings are still visible.
    let views = [(&first, 1.), (&second, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (bytes, draws, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert_eq!((bytes, draws.len(), submitted), (0, 17, 17));
    assert_eq!(textures.requests(), 64);
    Ok(())
}

#[tokio::test]
async fn high_density_thumbnails_share_bounded_pages() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let doc = thumbnail_grid(&assets, 128, 128, 128., |_| 72, 31)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&doc, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (bytes, draws, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert_eq!(bytes, 0);
    assert_eq!((draws.len(), submitted), (2, 2));
    assert!(textures.bytes() < 5 * 1024 * 1024);
    Ok(())
}

#[tokio::test]
async fn mixed_thumbnail_shapes_share_space_without_empty_megabytes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    let mut pixels = 0;
    for i in 0..16u8 {
        let h = 30 + u32::from(i) * 2;
        let raw = CanvasRaster::from_rgba(64, h, [i, 46, 64, 255].repeat(64 * h as usize))?;
        let image = CanvasImage::paste(&assets, &raw)?;
        doc = image.place(
            &doc,
            [
                (f64::from(i % 4) - 1.5) * 90.,
                (f64::from(i / 4) - 1.5) * 90.,
            ],
            Some(64.0.try_into()?),
        )?;
        pixels += 64 * h as usize;
    }
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&doc, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (_, draws, meshes) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    assert!(
        textures.bytes() <= pixels * 4 * 3,
        "16 aspect ratios used {} bytes for {} bytes of pixels",
        textures.bytes(),
        pixels * 4
    );
    assert!(draws.len() <= 2 && meshes <= 2, "one mesh per aspect ratio");
    Ok(())
}

#[tokio::test]
async fn a_lone_thumbnail_beside_large_images_only_pays_for_its_own_pixels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    for i in 0..16u8 {
        let side = if i == 0 { 64 } else { 128 };
        let raw =
            CanvasRaster::from_rgba(side, side, [i, 44, 78, 255].repeat((side * side) as usize))?;
        let image = CanvasImage::paste(&assets, &raw)?;
        doc = image.place(
            &doc,
            [
                (f64::from(i % 4) - 1.5) * 140.,
                (f64::from(i / 4) - 1.5) * 140.,
            ],
            Some(f64::from(side).try_into()?),
        )?;
    }
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    settle(&ctx, &mut textures, &assets, &[(&doc, 1.)]).await?;
    assert_eq!(textures.bytes(), 4 * (64 * 64 + 15 * 128 * 128));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Exercise a 120 MiB working set and a split view with a packed overview."]
async fn packed_overviews_yield_to_visible_detail_and_cold_pages_replace_warm_images() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut all = CanvasDocument::open(CanvasScene::blank()?)?;
    let mut first = all.clone();
    let mut almost = all.clone();
    let mut images = Vec::new();
    // Thirty overlapping 1024px images fill the working budget exactly.
    for i in 0..30u8 {
        let pixels = CanvasRaster::from_rgba(1024, 1024, [i, 221, 33, 255].repeat(1024 * 1024))?;
        let image = CanvasImage::paste(&assets, &pixels)?;
        all = image.place(&all, [0., 0.], Some(1024.0.try_into()?))?;
        if i == 15 {
            first = all.clone();
        } else if i == 28 {
            almost = all.clone();
        }
        images.push(image);
    }
    let ctx = Context::default();
    // A quick zoom into 120 MiB of potential detail should not retire
    // the badge while it is offscreen. Return before requesting any detail.
    let badge = CanvasRaster::from_rgba(32, 32, [99, 35, 41, 255].repeat(32 * 32))?;
    let badge = CanvasImage::paste(&assets, &badge)?;
    let contact = badge.place(&all, [2400., 0.], Some(1024.0.try_into()?))?;
    {
        let mut moving = CanvasTextures::default();
        let fitted = [(&contact, 0.0625)];
        settle(&ctx, &mut moving, &assets, &fitted).await?;
        let before = moving.get(badge.digest()).unwrap();
        let reads = moving.requests();
        assert_eq!(layout(&ctx, &mut moving, &assets, &[(&contact, 1.)], 0.), 0);
        assert_eq!(layout(&ctx, &mut moving, &assets, &fitted, 0.), 0);
        assert_eq!(
            moving.get(badge.digest()),
            Some(before),
            "lost the badge during a quick zoom"
        );
        assert_eq!(moving.requests(), reads);
    }
    // With 29 native images, a filtered overview and a second page
    // each fit, but together they consume more than the remaining 4 MiB.
    // Keeping just one image on that second page pins its full allocation.
    let grid = thumbnail_grid(&assets, 56, 128, 128., |_| 128, 27)?;
    let pixel = CanvasRaster::from_rgba(128, 128, [0, 0, 27, 255].repeat(128 * 128))?;
    let pinned = CanvasImage::paste(&assets, &pixel)?.place(&almost, [0., 0.], None)?;
    for (keep, detail) in [(false, &almost), (true, &pinned)] {
        let mut cache = CanvasTextures::default();
        let small = (&first, 0.125);
        settle(&ctx, &mut cache, &assets, &[small]).await?;
        let (_, initial, _) = painted_layout(&ctx, &mut cache, &assets, &[small], 0.);
        assert_eq!(initial.len(), 1);
        settle(&ctx, &mut cache, &assets, &[small, (&first, 1.)]).await?;
        settle(&ctx, &mut cache, &assets, &[(&grid, 1.)]).await?;
        let sheet = 56 * 130 * 130 * 4;
        let filtered = 16 * 130 * 130 * 4;
        assert_eq!(cache.bytes(), 64 * 1024 * 1024 + sheet + filtered);
        let panes = [small, (detail, 1.)];
        settle(&ctx, &mut cache, &assets, &panes).await?;
        let (bytes, ids, _) = painted_layout(&ctx, &mut cache, &assets, &panes, 0.);
        assert_eq!(bytes, 0);
        assert_eq!(ids[0] == initial[0], !keep, "wrong page yielded");
        for image in &images[..29] {
            assert_eq!(cache.resident(image.digest()).unwrap().size, [1024; 2]);
        }
        if keep {
            assert!(cache.bytes() >= 116 * 1024 * 1024 + sheet);
        } else {
            assert_eq!(cache.bytes(), 116 * 1024 * 1024 + filtered);
        }
    }
    let mut textures = CanvasTextures::default();
    let overview = (&first, 0.0625);
    settle(&ctx, &mut textures, &assets, &[overview]).await?;
    assert_eq!(
        painted_layout(&ctx, &mut textures, &assets, &[overview], 0.).2,
        1
    );
    settle(&ctx, &mut textures, &assets, &[overview, (&first, 1.)]).await?;
    let both = [overview, (&all, 1.)];
    settle(&ctx, &mut textures, &assets, &both).await?;
    let native = images
        .iter()
        .filter(|image| {
            textures
                .resident(image.digest())
                .is_some_and(|r| r.size == [1024; 2])
        })
        .count();
    println!("CTCANVAS split native={native} bytes={}", textures.bytes());
    for _ in 0..6 {
        assert_eq!(
            layout(&ctx, &mut textures, &assets, &both, 0.),
            0,
            "unstable levels"
        );
    }
    // Move to a new grid. Each previous resident is smaller than the
    // required 256-slot sheet. All previous images are now offscreen.
    let mut grid = CanvasDocument::open(CanvasScene::blank()?)?;
    for i in 0..=u8::MAX {
        let pixels = CanvasRaster::from_rgba(64, 64, [i, 41, 218, 255].repeat(64 * 64))?;
        let image = CanvasImage::paste(&assets, &pixels)?;
        grid = image.place(&grid, [0., 0.], Some(64.0.try_into()?))?;
    }
    let views = [(&grid, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (_, draws, meshes) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    println!(
        "CTCANVAS new_grid_meshes={meshes} bytes={}",
        textures.bytes()
    );
    assert_eq!(
        native,
        images.len(),
        "the optional pane cost a visible primary"
    );
    assert_eq!(
        (draws.len(), meshes),
        (1, 1),
        "offscreen textures prevented batching"
    );

    // The first few arrivals after a full page belong to the same grid.
    // They should share one row even when each arrived on a different pass.
    for i in 0..4u8 {
        let pixels = CanvasRaster::from_rgba(64, 64, [i, 39, 218, 255].repeat(64 * 64))?;
        let image = CanvasImage::paste(&assets, &pixels)?;
        grid = image.place(&grid, [0., 0.], Some(64.0.try_into()?))?;
        let views = [(&grid, 1.)];
        settle(&ctx, &mut textures, &assets, &views).await?;
        let (_, draws, meshes) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
        assert_eq!(
            (draws.len(), meshes),
            (2, 2),
            "new arrivals fragmented one row"
        );
    }
    Ok(())
}

#[tokio::test]
async fn overlapping_images_keep_both_layers_around_a_drawing_element() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasAction;
    use cloud_terrastodon_excalidraw::CanvasElementKind;
    use cloud_terrastodon_excalidraw::CanvasRect;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    let source = CanvasRaster::from_rgba(32, 18, [10, 20, 30, 125].repeat(32 * 18))?;
    let image = CanvasImage::paste(&assets, &source)?;
    for x in [-12., -4.] {
        doc = image.place(&doc, [x, 0.], Some(88.0.try_into()?))?;
    }
    doc = doc.apply(&[CanvasAction::Shape {
        kind: CanvasElementKind::Rectangle,
        bounds: CanvasRect {
            x: -20.,
            y: -20.,
            width: 40.,
            height: 40.,
        },
    }])?;
    for x in [4., 12.] {
        doc = image.place(&doc, [x, 0.], Some(88.0.try_into()?))?;
    }
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&doc, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    let (uploaded, draws, submitted) = painted_layout(&ctx, &mut textures, &assets, &views, 0.);
    let id = textures.get(image.digest()).unwrap();
    assert_eq!(uploaded, 0);
    assert_eq!(
        draws,
        [id, id],
        "the middle element must separate both image layers"
    );
    assert_eq!(submitted, 2, "build one mesh for each image layer");
    Ok(())
}

#[test]
fn cold_image_runs_keep_their_layer_order_rotation_and_opacity() -> Result<()> {
    use eframe::egui::Color32;
    use eframe::egui::Shape;
    use eframe::egui::emath::Rot2;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let json = r##"{
        "type":"excalidraw", "version":2,
        "elements":[
            {"id":"a","type":"image","fileId":"f","x":-20,"y":0,"width":40,"height":24},
            {"id":"b","type":"image","fileId":"f","x":0,"y":0,"width":40,"height":24},
            {"id":"c","type":"rectangle","x":1,"y":0,"width":20,"height":24,"backgroundColor":"#151515"},
            {"id":"d","type":"image","fileId":"f","x":-100,"y":-24,"width":200,"height":48,
             "angle":1.5707963267948966,"opacity":50},
            {"id":"e","type":"image","fileId":"missing","x":0,"y":0,"width":40,"height":24},
            {"id":"hidden","type":"image","fileId":"absent","x":50,"y":0,"width":40,"height":24,"opacity":0},
            {"id":"offscreen","type":"image","fileId":"f","x":900,"y":900,"width":40,"height":24}
        ],
        "files":{"f":{"id":"f","mimeType":"image/svg+xml","created":1,
            "dataURL":"data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSIxMCIgaGVpZ2h0PSIxMCIvPg=="}}
    }"##;
    let scene = CanvasScene::import_excalidraw(json, &assets)?;
    let doc = CanvasDocument::open(scene)?;
    let ctx = Context::default();
    let area = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let view = CanvasViewport {
        size: [400., 400.],
        ..Default::default()
    };
    let mut textures = CanvasTextures::default();
    // Inspect the very first paint, before the texture pass launches any readers.
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(area),
            ..Default::default()
        },
        |ui| {
            let painter = CanvasPainter::new(ui.id(), ui.painter(), area, view);
            let images = painter.scene(&doc, &mut textures, None);
            assert_eq!(
                (images.waiting, images.shown, images.issues.len()),
                (3, 0, 2)
            );
            assert_eq!(images.issues[1].element.0, "hidden");
        },
    );
    output.textures_delta.clear();
    let mut meshes = Vec::new();
    let mut label = None;
    let mut shape = None;
    for (index, part) in output.shapes.iter().enumerate() {
        match &part.shape {
            Shape::Mesh(mesh) => meshes.push((index, mesh)),
            Shape::Text(text) if text.galley.text() == "Loading image…" => {
                label = Some((index, text));
            }
            Shape::Rect(rect) if rect.fill == Color32::from_gray(21) => shape = Some(index),
            _ => {}
        }
    }
    assert_eq!(meshes.len(), 3);
    let (first, pair) = meshes[0];
    let (second, rotated) = meshes[1];
    let (third, issue) = meshes[2];
    let shape = shape.unwrap();
    assert!(first < shape && shape < second);
    assert_eq!(pair.vertices.len(), 8);
    let bounds = rotated.calc_bounds();
    assert!((bounds.center() - area.center()).length() < 0.01);
    assert!((bounds.size() - vec2(48., 200.)).length() < 0.01);
    assert!(
        rotated
            .vertices
            .iter()
            .all(|v| v.color.a().abs_diff(128) <= 1)
    );
    let (index, label) = label.unwrap();
    assert!(second < index && index < third);
    assert!((label.angle - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    // TextShape stores the adjusted origin rather than a separate anchor.
    let center = label.pos + Rot2::from_angle(label.angle) * label.galley.rect.center().to_vec2();
    assert!(center.distance(bounds.center()) < 0.01);
    assert!(!label.galley.job.sections.is_empty());
    assert!(
        label
            .galley
            .job
            .sections
            .iter()
            .all(|s| s.format.color.a().abs_diff(128) <= 1)
    );
    // A deliberately invisible element still has a visible entry in the
    // issues menu. Its placeholder must not obscure the drawing below.
    assert_eq!(issue.vertices.len(), 8);
    assert!(issue.vertices[4..].iter().all(|v| v.color.a() == 0));
    assert_ne!(issue.vertices[0].color, pair.vertices[0].color);
    Ok(())
}

#[tokio::test]
async fn collapsed_images_never_enqueue_a_texture_or_read_the_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    // A valid 10 × 10 SVG shared by four collapsed image elements.
    let json = r#"{
        "type":"excalidraw", "version":2,
        "elements":[
            {"id":"a","type":"image","fileId":"f","x":0,"y":0,"width":0,"height":12},
            {"id":"b","type":"image","fileId":"f","x":0,"y":0,"width":8,"height":0},
            {"id":"c","type":"image","fileId":"f","x":0,"y":0,"width":0,"height":0},
            {"id":"d","type":"image","fileId":"f","x":0,"y":0,"width":1e-80,"height":12}
        ],
        "files":{"f":{"id":"f","mimeType":"image/svg+xml","created":1,
            "dataURL":"data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSIxMCIgaGVpZ2h0PSIxMCIvPg=="}}
    }"#;
    let scene = CanvasScene::import_excalidraw(json, &assets)?;
    assert!(scene.asset("f").unwrap().digest().is_some());
    let doc = CanvasDocument::open(scene)?;
    assert_eq!(doc.drawing().elements.len(), 4);
    layout(&ctx, &mut textures, &assets, &[(&doc, 1.)], 0.);
    assert_eq!(textures.requests(), 0);
    assert!(textures.settled());
    Ok(())
}

#[tokio::test]
async fn overview_and_detail_paint_distinct_levels_without_reloading_the_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let raw = CanvasRaster::from_rgba(1280, 720, [30, 70, 125, 255].repeat(1280 * 720))?;
    let image = CanvasImage::paste(&assets, &raw)?;
    let doc = image.place(
        &CanvasDocument::open(CanvasScene::blank()?)?,
        [0., 0.],
        Some(1280.0.try_into()?),
    )?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let full = (&doc, 1.);
    let small = (&doc, 0.1);
    settle(&ctx, &mut textures, &assets, &[full]).await?;
    let native = textures.get(image.digest()).unwrap();
    let initial = textures.requests();
    // Do not fetch new levels for every intermediate step of a pinch.
    for zoom in [0.5, 0.25, 0.1] {
        assert_eq!(layout(&ctx, &mut textures, &assets, &[(&doc, zoom)], 0.), 0);
        assert_eq!(textures.requests(), initial);
    }
    settle(&ctx, &mut textures, &assets, &[small]).await?;
    let (bytes, tiny, _) = painted_layout(&ctx, &mut textures, &assets, &[small], 0.);
    assert_eq!(bytes, 0);
    assert_eq!(tiny.len(), 1);
    assert_ne!(
        tiny[0], native,
        "Overview still samples the full-size texture"
    );
    assert_eq!(
        ctx.tex_manager().read().meta(tiny[0]).unwrap().size,
        [128, 72]
    );
    let both = [small, full];
    settle(&ctx, &mut textures, &assets, &both).await?;
    for _ in 0..10 {
        let (bytes, ids, _) = painted_layout(&ctx, &mut textures, &assets, &both, 0.);
        assert_eq!(ids, [tiny[0], native]);
        assert_eq!(bytes, 0);
    }
    assert_eq!(textures.source_decodes(), 1);
    assert_eq!(textures.requests(), initial + 1);
    assert_eq!(textures.bytes(), (1280 * 720 + 128 * 72) * 4);
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn relieved_pressure_withdraws_a_pending_shrink_before_it_can_replace_native_detail()
-> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasImageMime;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let raw = CanvasRaster::from_rgba(2560, 1440, [7, 16, 210, 255].repeat(2560 * 1440))?;
    let image = CanvasImage::paste(&assets, &raw)?;
    let empty = CanvasDocument::open(CanvasScene::blank()?)?;
    let detail = image.place(&empty, [0., 0.], Some(2560.0.try_into()?))?;
    let mut overview = image.place(&empty, [0., 0.], Some(256.0.try_into()?))?;
    // These four square requests fit alongside the small version of the
    // screenshot, but not beside its 14 MiB native texture.
    for (i, width) in [4096., 2048., 2048., 2048.].into_iter().enumerate() {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle cx="5" cy="5" r="{i}"/></svg>"#
        );
        let bounds = CanvasImage::placement(
            [10, 10],
            overview.viewport,
            [0., 0.],
            Some(width.try_into()?),
        )?;
        overview = overview.insert_image(&assets, svg.as_bytes(), CanvasImageMime::Svg, bounds)?;
    }
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    settle(&ctx, &mut textures, &assets, &[(&detail, 1.)]).await?;
    let original = textures.get(image.digest()).unwrap();
    let requests = textures.requests();
    let uploads = textures.uploads();
    // No yield between frames. The queued shrink cannot finish before the
    // source is once again the only visible image at native resolution.
    assert_eq!(
        layout(&ctx, &mut textures, &assets, &[(&overview, 1.)], 0.),
        0
    );
    assert_eq!(textures.requests(), requests + 1);
    assert!(!textures.settled());
    assert_eq!(
        layout(&ctx, &mut textures, &assets, &[(&detail, 1.)], 0.),
        0
    );
    assert!(
        textures.settled(),
        "The obsolete shrink remained in the queue"
    );
    tokio::task::yield_now().await;
    settle(&ctx, &mut textures, &assets, &[(&detail, 1.)]).await?;
    assert_eq!(textures.get(image.digest()), Some(original));
    assert_eq!(textures.requests(), requests + 1);
    assert_eq!(textures.uploads(), uploads);

    // Repeat with an intermediate resident level. After pressure clears,
    // native detail must be the very next publication, with no blur first.
    let medium = image.place(&empty, [0., 0.], Some(2048.0.try_into()?))?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    settle(&ctx, &mut textures, &assets, &[(&medium, 1.)]).await?;
    assert_eq!(
        textures.resident(image.digest()).unwrap().size,
        [2048, 1152]
    );
    let requests = textures.requests();
    let uploads = textures.uploads();
    assert_eq!(
        layout(&ctx, &mut textures, &assets, &[(&overview, 1.)], 0.),
        0
    );
    assert_eq!(textures.requests(), requests + 1);
    assert_eq!(
        layout(&ctx, &mut textures, &assets, &[(&detail, 1.)], 0.),
        0
    );
    assert_eq!(
        textures.requests(),
        requests + 2,
        "Expected an immediate upgrade"
    );
    settle(&ctx, &mut textures, &assets, &[(&detail, 1.)]).await?;
    assert_eq!(
        textures.resident(image.digest()).unwrap().size,
        [2560, 1440]
    );
    assert_eq!(textures.requests(), requests + 2);
    assert_eq!(textures.uploads(), uploads + 1);
    Ok(())
}

#[tokio::test]
async fn long_thin_screenshots_use_the_supported_texture_side_within_budget() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    for [w, h] in [[8192, 128], [128, 8192]] {
        let pixels = [47, 87, 114, 255].repeat((w * h) as usize);
        let image = CanvasImage::paste(&assets, &CanvasRaster::from_rgba(w, h, pixels)?)?;
        let doc = image.place(
            &CanvasDocument::open(CanvasScene::blank()?)?,
            [0., 0.],
            Some(f64::from(w).try_into()?),
        )?;
        let ctx = Context::default();
        let mut textures = CanvasTextures::default();
        settle(&ctx, &mut textures, &assets, &[(&doc, 1.)]).await?;
        let level = textures.resident(image.digest()).unwrap();
        assert_eq!(level.size, [w as usize, h as usize]);
        assert_eq!(textures.bytes(), 4 * (w * h) as usize);
        assert_eq!(textures.source_decodes(), 1);
        assert_eq!(textures.requests(), 2);

        // The ordinary one-pane harness advertises a 4096-pixel device.
        let ctx = Context::default();
        let mut limited = CanvasTextures::default();
        timeout(Duration::from_secs(15), async {
            loop {
                frame(&ctx, &mut limited, &assets, &doc, CanvasViewport::default());
                if limited.settled() {
                    break;
                }
                sleep(Duration::from_millis(4)).await;
            }
        })
        .await?;
        assert_eq!(
            limited.resident(image.digest()).unwrap().size,
            [w as usize / 2, h as usize / 2]
        );
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stationary_thumbnail_cannot_start_or_keep_another_views_moving_detail() -> Result<()> {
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
    let small = (&doc, 0.03);
    settle(&ctx, &mut textures, &assets, &[small, small]).await?;
    let key = image.digest();
    let preview = textures.get(key).unwrap();
    let bytes = textures.bytes();
    let reads = textures.requests();
    assert_eq!(textures.source_decodes(), 0);
    for (i, zoom) in [0.25, 0.5, 0.75, 0.9, 1.0].into_iter().enumerate() {
        let submitted = layout(
            &ctx,
            &mut textures,
            &assets,
            &[small, (&doc, zoom)],
            i as f32 * 8.,
        );
        assert_eq!(submitted, 0);
        assert_eq!(textures.requests(), reads);
        assert_eq!(textures.get(key), Some(preview));
        assert!(!textures.settled());
        sleep(Duration::from_millis(16)).await;
    }
    timeout(Duration::from_secs(20), async {
        loop {
            layout(&ctx, &mut textures, &assets, &[small, (&doc, 1.)], 0.);
            if textures.bytes() > bytes {
                break;
            }
            sleep(Duration::from_millis(4)).await;
        }
    })
    .await?;
    assert_eq!(textures.get(key), Some(preview));
    assert_eq!(textures.requests(), reads + 1);
    // Zooming out in the second pane withdraws permission for every
    // remaining detail band in this same pass.
    assert_eq!(layout(&ctx, &mut textures, &assets, &[small, small], 4.), 0);
    assert_eq!(textures.bytes(), bytes);
    assert_eq!(textures.get(key), Some(preview));
    assert!(textures.settled());
    for _ in 0..6 {
        assert_eq!(layout(&ctx, &mut textures, &assets, &[small, small], 0.), 0);
    }
    assert_eq!(textures.source_decodes(), 1);
    assert_eq!(textures.uploads(), 1);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_visible_4k_screenshots_reach_native_resolution_together() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    let mut images = Vec::new();
    for i in 0..2 {
        let image = CanvasImage::paste(&assets, &screenshot(i)?)?;
        doc = image.place(
            &doc,
            [(i as f64 - 0.5) * WIDTH as f64, 0.],
            Some((WIDTH as f64).try_into()?),
        )?;
        images.push(image);
    }
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let views = [(&doc, 1.)];
    settle(&ctx, &mut textures, &assets, &views).await?;
    assert_eq!(
        textures.bytes(),
        2 * CanvasTextureBand::bytes([WIDTH, HEIGHT])
    );
    for image in &images {
        assert_eq!(
            textures.resident(image.digest()).unwrap().size,
            [WIDTH, HEIGHT]
        );
    }
    for _ in 0..8 {
        assert_eq!(layout(&ctx, &mut textures, &assets, &views, 0.), 0);
    }
    assert_eq!(textures.source_decodes(), 2);
    assert_eq!(textures.requests(), 4);
    assert_eq!(textures.uploads(), 4);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Measure four separately warmed native 4K views becoming visible together."]
async fn rejoining_warm_4k_views_keeps_room_to_replace_a_preview() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let empty = CanvasDocument::open(CanvasScene::blank()?)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let mut all = empty.clone();
    let mut images = Vec::new();
    // Retaining all four at native resolution would leave less space than a
    // single 1024px replacement, even though the visible working set fits.
    for i in 0..4 {
        let image = CanvasImage::paste(&assets, &screenshot(i)?)?;
        let single = image.place(&empty, [0., 0.], Some((WIDTH as f64).try_into()?))?;
        settle(&ctx, &mut textures, &assets, &[(&single, 1.)]).await?;
        assert_eq!(
            textures.resident(image.digest()).unwrap().size,
            [WIDTH, HEIGHT]
        );
        let x = if i % 2 == 0 { -1. } else { 1. };
        let y = if i < 2 { -1. } else { 1. };
        all = image.place(
            &all,
            [
                x * (WIDTH as f64 / 2. + 48.),
                y * (HEIGHT as f64 / 2. + 48.),
            ],
            Some((WIDTH as f64).try_into()?),
        )?;
        images.push(image);
    }
    let prior = textures.bytes();
    assert!(prior <= CanvasTexturePlan::WORKING);
    let badge = CanvasRaster::from_rgba(128, 128, [16, 94, 233, 255].repeat(128 * 128))?;
    let image = CanvasImage::paste(&assets, &badge)?;
    all = image.place(&all, [0., 0.], Some(128.0.try_into()?))?;
    images.push(image);
    let views = [(&all, 1.)];
    let mut frames = 0;
    let mut peak = prior;
    let mut max_upload = 0;
    let start = Instant::now();
    let mut seen = [false; 5];
    timeout(Duration::from_secs(20), async {
        loop {
            max_upload = max_upload.max(layout(&ctx, &mut textures, &assets, &views, 0.));
            peak = peak.max(textures.bytes());
            for (slot, source) in seen.iter_mut().zip(&images) {
                let present = textures.get(source.digest()).is_some();
                assert!(!*slot || present, "visible texture disappeared");
                *slot = present;
            }
            frames += 1;
            if textures.settled() {
                break;
            }
            sleep(Duration::from_millis(4)).await;
        }
    }).await.map_err(|_| eyre!(
        "Rejoined views stalled after {frames} frames, seen={seen:?} initial={prior} now={} requests={} uploads={}",
        textures.bytes(), textures.requests(), textures.uploads()
    ))?;
    assert!(seen.into_iter().all(|visible| visible));
    assert!(
        images
            .iter()
            .all(|image| textures.error(image.digest()).is_none())
    );
    assert!(textures.bytes() <= CanvasTexturePlan::WORKING);
    let reads = textures.requests();
    for _ in 0..20 {
        assert_eq!(layout(&ctx, &mut textures, &assets, &views, 0.), 0);
    }
    assert_eq!(textures.requests(), reads);
    println!(
        "CTCANVAS rejoin sources=5 frames={frames} elapsed_ms={:.2} prior_mib={:.3} peak_mib={:.3} final_mib={:.3} max_frame_mib={:.3} idle_reads=0",
        start.elapsed().as_secs_f64() * 1000.,
        prior as f64 / MIB,
        peak as f64 / MIB,
        textures.bytes() as f64 / MIB,
        max_upload as f64 / MIB,
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Measure overlapping 4K square upgrades, including split panes and near-budget staging."]
async fn large_upgrades_keep_every_visible_neighbor() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let blank = CanvasDocument::open(CanvasScene::blank()?)?;
    let mut images = Vec::new();
    for (index, (w, h)) in [
        (4096, 4096),
        (2048, 2048),
        (2048, 2048),
        (2048, 2048),
        (1024, 896),
        (1024, 896),
    ]
    .into_iter()
    .enumerate()
    {
        let rgba = [index as u8 * 22, 166, 220, 255].repeat((w * h) as usize);
        let raw = CanvasRaster::from_rgba(w, h, rgba)?;
        images.push(CanvasImage::paste(&assets, &raw)?);
    }
    let focus = images[0].place(&blank, [0., 0.], Some(4096.0.try_into()?))?;
    for (count, split) in [(4, false), (4, true), (6, true)] {
        let mut warm = images[0].place(&blank, [0., 0.], Some(2048.0.try_into()?))?;
        let mut neighbors = blank.clone();
        let mut full = focus.clone();
        if count == 6 {
            // This second, visible copy merits a 1 MiB filtered level while
            // warm. Upgrading the first copy will leave less than that free.
            warm = images[0].place(&warm, [0., 0.], Some(512.0.try_into()?))?;
            neighbors = images[0].place(&neighbors, [0., 0.], Some(512.0.try_into()?))?;
        }
        let mut expected = CanvasTextureBand::bytes([4096; 2]);
        for (i, image) in images.iter().enumerate().take(count).skip(1) {
            let size = if i <= 3 { [2048, 2048] } else { [1024, 896] };
            expected += CanvasTextureBand::bytes(size);
            // Give each neighbor a different center in the shared viewport.
            let center = [i as f64 * 40. - 100., 40.];
            for target in [&mut warm, &mut neighbors, &mut full] {
                *target = image.place(target, center, Some((size[0] as f64).try_into()?))?;
            }
        }
        let ctx = Context::default();
        let mut textures = CanvasTextures::default();
        settle(&ctx, &mut textures, &assets, &[(&warm, 1.)]).await?;
        let key = images[0].digest();
        assert_eq!(textures.resident(key).unwrap().size, [2048; 2]);
        if count == 6 {
            let other = images[1..count]
                .iter()
                .map(|item| textures.resident(item.digest()).unwrap().bytes)
                .sum::<usize>();
            assert_eq!(
                textures.bytes(),
                other + textures.resident(key).unwrap().bytes + 512 * 512 * 4
            );
        }
        let stable = images[1..count]
            .iter()
            .map(|image| (image.digest(), textures.get(image.digest()).unwrap()))
            .collect::<Vec<_>>();
        let views = if split {
            vec![(&focus, 1.), (&neighbors, 1.)]
        } else {
            vec![(&full, 1.)]
        };
        let initial = textures.source_decodes();
        let mut peak = 0;
        let mut max_upload = 0;
        let mut frames = 0;
        let start = Instant::now();
        timeout(Duration::from_secs(60), async {
            loop {
                max_upload = max_upload.max(layout(&ctx, &mut textures, &assets, &views, 0.));
                peak = peak.max(textures.bytes());
                frames += 1;
                for &(other, handle) in &stable {
                    assert_eq!(
                        textures.get(other),
                        Some(handle),
                        "visible neighbor lost its level"
                    );
                }
                assert!(textures.get(key).is_some(), "preview disappeared");
                if textures.settled() {
                    break;
                }
                sleep(Duration::from_millis(4)).await;
            }
        })
        .await?;
        assert_eq!(textures.resident(key).unwrap().size, [4096; 2]);
        assert_eq!(textures.bytes(), expected);
        assert_eq!(textures.source_decodes(), initial + 1);
        let reads = textures.requests();
        for _ in 0..20 {
            assert_eq!(layout(&ctx, &mut textures, &assets, &views, 0.), 0);
        }
        assert_eq!(textures.requests(), reads);
        if count == 6 {
            assert!(peak > 120 * 1024 * 1024);
        }
        println!(
            "CTCANVAS pressure sources={count} split={split} frames={frames} elapsed_ms={:.2} peak_mib={:.3} final_mib={:.3} max_frame_mib={:.3} extra_decodes={} neighbor_evictions=0",
            start.elapsed().as_secs_f64() * 1000.,
            peak as f64 / MIB,
            expected as f64 / MIB,
            max_upload as f64 / MIB,
            textures.source_decodes() - initial
        );
    }

    // With idle pages, both steady states fit within WORKING. The old
    // 2048px level and its 4096px replacement only fit together if the
    // pages yield. Avoid a needless intermediate drop to 1024px.
    let grid = thumbnail_grid(&assets, 160, 128, 128., |_| 128, 35)?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    settle(&ctx, &mut textures, &assets, &[(&grid, 1.)]).await?;
    let sheets = textures.bytes();
    let mut warm = images[0].place(&blank, [0., 0.], Some(2048.0.try_into()?))?;
    let mut full = focus;
    let high = CanvasTextureBand::bytes([4096; 2]);
    let mut expected = high;
    for (i, size) in [
        (1, [2048, 2048]),
        (2, [2048, 2048]),
        (4, [1024, 896]),
        (5, [1024, 896]),
    ] {
        expected += CanvasTextureBand::bytes(size);
        for target in [&mut warm, &mut full] {
            *target = images[i].place(target, [0., 0.], Some((size[0] as f64).try_into()?))?;
        }
    }
    settle(&ctx, &mut textures, &assets, &[(&warm, 1.)]).await?;
    let resident = textures.resident(images[0].digest()).unwrap();
    assert_eq!(resident.size, [2048; 2]);
    let old = resident.bytes;
    assert_eq!(textures.bytes(), expected - high + old + sheets);
    assert!(expected + sheets <= CanvasTexturePlan::WORKING);
    assert!(expected + old <= CanvasTextures::BUDGET);
    assert!(expected + sheets + old > CanvasTextures::BUDGET);
    let requests = textures.requests();
    settle(&ctx, &mut textures, &assets, &[(&full, 1.)]).await?;
    println!(
        "CTCANVAS overlap active_mib={:.3} idle_mib={:.3} old_mib={:.3} requests={}",
        expected as f64 / MIB,
        sheets as f64 / MIB,
        old as f64 / MIB,
        textures.requests() - requests
    );
    assert_eq!(
        textures.requests() - requests,
        1,
        "unexpected intermediate level"
    );
    assert_eq!(
        textures.resident(images[0].digest()).unwrap().size,
        [4096; 2]
    );
    assert_eq!(textures.bytes(), expected);
    Ok(())
}

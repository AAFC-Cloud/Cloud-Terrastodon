use super::canvas_painter::CanvasPainter;
use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasImageInput;
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasScene;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Context;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::TextureId;
use eframe::egui::vec2;
use eyre::Result;
use eyre::ensure;
use std::collections::HashSet;
use std::hint::black_box;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationToken;

pub(super) mod pressure;
mod uploads;

const WIDTH: usize = 3840;
const HEIGHT: usize = 2160;
const MIB: f64 = 1024. * 1024.;

/// Distinct synthetic desktop screenshots, drawn from rectangles in memory.
/// No external services, clipboard contents or production screenshots.
pub(super) fn screenshot(index: usize) -> Result<CanvasRaster> {
    let mut pixels = [245, 247, 252, 255].repeat(WIDTH * HEIGHT);
    let mut bar = |x: usize, y: usize, w: usize, h: usize, rgb: [u8; 3]| {
        let row = [rgb[0], rgb[1], rgb[2], 255].repeat(w);
        for top in y..(y + h) {
            let start = (top * WIDTH + x) * 4;
            pixels[start..start + row.len()].copy_from_slice(&row);
        }
    };
    let tint = [
        (index * 31 % 150 + 20) as u8,
        (index * 7 % 132 + 42) as u8,
        (index * 43 % 114 + 125) as u8,
    ];
    bar(0, 0, WIDTH, 98, tint);
    bar(0, 98, 496, HEIGHT - 98, [32, 38, 56]);
    bar(38, 33, 286, 27, [255, 255, 255]);
    for row in 0..25 {
        let y = 178 + row * 70;
        bar(32, y, 35, 35, tint);
        bar(
            98,
            y + 8,
            139 + (row * 87 + index) % 209,
            14,
            [184, 192, 212],
        );
    }
    for col in 0..4 {
        let left = 560 + col * 807;
        bar(left, 166, 774, 388, [255; 3]);
        bar(left + 39, 206, 240, 19, [47, 60, 91]);
        for n in 0..60 {
            let height = 23 + ((n * 131 + col * 257 + index * 97) % 197);
            bar(left + 36 + n * 12, 520 - height, 8, height, tint);
        }
    }
    bar(560, 611, 3195, 1464, [255; 3]);
    for row in 0..40 {
        let y = 636 + row * 35;
        if row % 2 == 0 {
            bar(560, y - 3, 3195, 32, [243, 244, 249]);
        }
        for col in 0..7 {
            let left = 595 + col * 446;
            let words = 5 + ((index + row + col) % 10);
            for n in 0..words {
                let h = 4 + (n * 997 + row * 43 + col * 37 + index * 71) % 13;
                bar(
                    left + n * 21,
                    y + 19 - h,
                    10 + (h % 7),
                    h,
                    if col == 0 { tint } else { [80, 92, 119] },
                );
            }
        }
    }
    CanvasRaster::from_rgba(WIDTH as u32, HEIGHT as u32, pixels)
}

/// A full-color counterpart to the indexed dashboard. Four distinct
/// heat maps have smooth gradients and fine dither, leaving the sidebar,
/// table and image dimensions identical. Build the source tile only once
/// so a timed paste mainly pays for transferring the screenshot pixels.
pub(super) fn full_color_screenshot(index: usize) -> Result<CanvasRaster> {
    use std::f64::consts::TAU;
    use std::sync::OnceLock;

    const W: usize = 704;
    const H: usize = 264;
    static SURFACE: OnceLock<Vec<u8>> = OnceLock::new();
    let pixels = SURFACE.get_or_init(|| {
        let mut data = Vec::with_capacity(W * 2 * H * 4);
        let mut noise = 17_u32;
        for y in 0..H {
            let line = data.len();
            let v = y as f64 / H as f64;
            for x in 0..W {
                let u = TAU * x as f64 / W as f64;
                let wave = 0.5
                    + (2. * u + 5. * v).sin() * 0.26
                    + (3. * u - 8. * v).cos() * 0.17
                    + (5. * u + 16. * v).sin() * 0.07;
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                let grain = |bits: u32| f64::from((noise >> bits) & 15) - 7.;
                data.extend_from_slice(&[
                    (35. + 202. * wave.powi(3) + grain(8)) as u8,
                    (38. + 184. * wave + grain(16)) as u8,
                    (104. + 92. * (wave * 3.8).sin() + grain(24)) as u8,
                    255,
                ]);
            }
            // Adjacent copies allow a horizontal offset with no per-pixel
            // arithmetic in the paste worker.
            data.extend_from_within(line..);
        }
        data
    });
    let mut rgba = screenshot(index)?.into_bytes();
    for col in 0..4 {
        let x = 595 + col * 807;
        let shift = (index * 47 + col * 137) % W;
        for y in 0..H {
            let start = ((256 + y) * WIDTH + x) * 4;
            let from = (y * 2 * W + shift) * 4;
            rgba[start..start + W * 4].copy_from_slice(&pixels[from..from + W * 4]);
        }
    }
    CanvasRaster::from_rgba(WIDTH as u32, HEIGHT as u32, rgba)
}

/// Surface-only CPU time includes egui layout, scene traversal, texture
/// submission and tessellation. A headless frame has no GPU presentation.
fn frame(
    ctx: &Context,
    textures: &mut CanvasTextures,
    assets: &CanvasAssets,
    doc: &CanvasDocument,
    view: CanvasViewport,
) -> (f64, usize, usize) {
    use eframe::egui::epaint::Primitive;

    let screen = Rect::from_min_size(Pos2::ZERO, vec2(view.size[0] as f32, view.size[1] as f32));
    let start = Instant::now();
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            max_texture_side: Some(4096),
            ..Default::default()
        },
        |ui| {
            let painter = CanvasPainter::new(ui.id(), ui.painter(), screen, view);
            painter.scene(doc, textures, None);
            textures.finish_pass(ctx, assets);
        },
    );
    let uploaded = upload_bytes(&output);
    assert!(uploaded <= CanvasTextures::PER_FRAME);
    assert!(textures.bytes() <= CanvasTextures::BUDGET);
    output.textures_delta.clear();
    let primitives = black_box(ctx.tessellate(output.shapes, output.pixels_per_point));
    let meshes = primitives
        .iter()
        .filter(|item| {
            matches!(&item.primitive,
                Primitive::Mesh(mesh) if mesh.texture_id != TextureId::default()
            )
        })
        .count();
    drop(primitives);
    (start.elapsed().as_secs_f64() * 1000., uploaded, meshes)
}

pub(super) fn upload_bytes(output: &eframe::egui::FullOutput) -> usize {
    output
        .textures_delta
        .set
        .iter()
        .filter(|(id, _)| **id != TextureId::default())
        .flat_map(|(_, deltas)| deltas)
        .map(|delta| {
            let [w, h] = delta.image.size();
            w * h * delta.image.bytes_per_pixel()
        })
        .sum()
}

pub(super) fn percentile(samples: &mut [f64], percent: usize) -> f64 {
    assert!(!samples.is_empty() && (1..=100).contains(&percent));
    samples.sort_by(f64::total_cmp);
    samples[(samples.len() * percent).div_ceil(100).saturating_sub(1)]
}

async fn measure(
    assets: &CanvasAssets,
    doc: &CanvasDocument,
    mut view: CanvasViewport,
    label: &str,
    scale: f32,
    mut textures: CanvasTextures,
) -> Result<(u64, u64, usize)> {
    let ctx = Context::default();
    ctx.set_pixels_per_point(scale);
    let visible: HashSet<_> = doc
        .drawing()
        .elements
        .iter()
        .filter(|e| e.visible_bounds().intersects(view.bounds()))
        .filter_map(|item| doc.scene().asset(item.file_id.as_deref()?)?.digest())
        .collect();
    let start = Instant::now();
    let mut last_upload = start;
    let mut first_image = None;
    let mut half_visible = None;
    let mut first_view = None;
    let mut uploaded = 0;
    let mut max_upload = 0;
    let mut cold_frames = Vec::new();
    loop {
        // Uploads at the end of the pass are painted on the next frame.
        let painted = visible
            .iter()
            .filter(|key| textures.get(key).is_some())
            .count();
        let (ms, bytes, _) = frame(&ctx, &mut textures, assets, doc, view);
        if bytes != 0 {
            last_upload = Instant::now();
        }
        cold_frames.push(ms);
        uploaded += bytes;
        max_upload = max_upload.max(bytes);
        for key in &visible {
            ensure!(
                textures.error(key).is_none(),
                "Image failed {:?}",
                textures.error(key)
            );
        }
        let elapsed = start.elapsed().as_secs_f64() * 1000.;
        if painted > 0 {
            first_image.get_or_insert(elapsed);
        }
        if painted >= visible.len().div_ceil(2) {
            half_visible.get_or_insert(elapsed);
        }
        if painted == visible.len() {
            first_view.get_or_insert(elapsed);
            if textures.settled() {
                break;
            }
        }
        ensure!(
            last_upload.elapsed() < Duration::from_secs(180),
            "Texture queue stalled after {painted} of {} visible images",
            visible.len()
        );
        // Let real blocking-worker completions arrive between headless frames.
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let cold = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(ctx.pixels_per_point(), scale);
    let requests = textures.requests();
    let mut samples = Vec::new();
    let center = view.center;
    let mut meshes = 0;
    for i in 0..180 {
        view.center[0] = center[0] + (i as f64 * 0.25).sin() * 3. / view.zoom;
        let (ms, bytes, draws) = frame(&ctx, &mut textures, assets, doc, view);
        meshes = meshes.max(draws);
        assert_eq!(
            bytes, 0,
            "Unexpected upload while panning within the same bounds"
        );
        samples.push(ms);
    }
    assert_eq!(
        textures.requests(),
        requests,
        "A warm frame unexpectedly scheduled an image read"
    );
    assert_eq!(textures.uploads(), requests);
    assert!(requests >= visible.len() as u64 && requests <= 2 * visible.len() as u64);
    assert!(uploaded >= textures.bytes());
    let first = first_view.unwrap();
    let initial = first_image.unwrap();
    let half = half_visible.unwrap();
    assert!(initial <= half && half <= first);
    assert!(textures.bytes() <= CanvasTextures::BUDGET);
    let p50 = percentile(&mut samples, 50);
    let p95 = percentile(&mut samples, 95);
    let cold95 = percentile(&mut cold_frames, 95);
    let levels = visible.iter().filter_map(|key| textures.resident(key));
    let packed = levels.clone().filter(|r| r.sheet.is_some()).count();
    let max_side = levels.flat_map(|r| r.size).max().unwrap_or_default();
    println!(
        "CTCANVAS count={} view={label} ppp={scale} zoom={:.3}% visible={} reads={requests} decodes={} submitted_mib={:.3} resident_mib={:.3} largest_frame_mib={:.3} first_image_ms={initial:.2} half_ms={half:.2} preview_ms={first:.2} ready_ms={cold:.2} cold_p95_ms={cold95:.3} warm_p50_ms={p50:.3} warm_p95_ms={p95:.3} meshes={meshes} packed={packed} max_side={max_side}",
        doc.drawing().elements.len(),
        view.zoom * 100.,
        visible.len(),
        textures.source_decodes(),
        uploaded as f64 / MIB,
        textures.bytes() as f64 / MIB,
        max_upload as f64 / MIB
    );
    Ok((requests, textures.source_decodes(), uploaded))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn visible_copies_share_one_upload_and_reuse_it_while_panning() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let assets = store.assets();
    let pixels = CanvasRaster::from_rgba(640, 360, [210, 220, 230, 255].repeat(640 * 360))?;
    let image = CanvasImage::paste(&assets, &pixels)?;
    let hidden = CanvasImage::paste(
        &assets,
        &CanvasRaster::from_rgba(4, 4, vec![255; 4 * 4 * 4])?,
    )?;
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    doc = image.place(&doc, [-110., 0.], Some(200.0.try_into()?))?;
    doc = image.place(&doc, [110., 0.], Some(200.0.try_into()?))?;
    doc = hidden.place(&doc, [3500., 0.], Some(200.0.try_into()?))?;
    let (reads, decodes, bytes) = measure(
        &assets,
        &doc,
        CanvasViewport::default(),
        "copies",
        1.,
        CanvasTextures::default(),
    )
    .await?;
    assert_eq!((reads, decodes), (1, 0));
    assert_eq!(bytes, 256 * 144 * 4);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn switching_between_overview_and_detail_reuses_resident_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let raw = CanvasRaster::from_rgba(1280, 720, [170, 190, 220, 255].repeat(1280 * 720))?;
    let image = CanvasImage::paste(&assets, &raw)?;
    let doc = image.place(
        &CanvasDocument::open(CanvasScene::blank()?)?,
        [0., 0.],
        Some(1280.0.try_into()?),
    )?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let mut view = CanvasViewport::default();
    for zoom in [0.1, 1., 0.1, 1., 0.1, 1.] {
        view.zoom = zoom;
        tokio::time::timeout(Duration::from_secs(12), async {
            loop {
                frame(&ctx, &mut textures, &assets, &doc, view);
                if textures.settled() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(3)).await;
            }
        })
        .await?;
        assert!(textures.get(image.digest()).is_some());
    }
    assert_eq!(textures.requests(), 2);
    assert_eq!(textures.source_decodes(), 1);
    assert_eq!(textures.bytes(), (1280 * 720 + 128 * 72) * 4);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn zoom_sharpens_after_a_pause_and_ignores_an_obsolete_background_read() -> Result<()> {
    let root = tempfile::tempdir()?;
    let assets = CanvasStore::new(root.path().to_owned()).assets();
    let image = CanvasImage::paste(
        &assets,
        &CanvasRaster::from_rgba(1280, 720, [52, 96, 182, 255].repeat(1280 * 720))?,
    )?;
    let doc = image.place(
        &CanvasDocument::open(CanvasScene::blank()?)?,
        [0., 0.],
        Some(1280.0.try_into()?),
    )?;
    let ctx = Context::default();
    let mut textures = CanvasTextures::default();
    let mut view = CanvasViewport {
        zoom: 0.12,
        ..CanvasViewport::default()
    };
    frame(&ctx, &mut textures, &assets, &doc, view);
    assert_eq!(textures.requests(), 1);
    view.center = [40_000., 40_000.];
    // A loaded result waiting on the render thread must not cause an
    // upload if no pane needs those pixels anymore.
    for _ in 0..2 {
        frame(&ctx, &mut textures, &assets, &doc, view);
    }
    assert!(textures.settled());
    assert_eq!(textures.uploads(), 0);
    view.center = [0., 0.];
    let wait = async |textures: &mut CanvasTextures, view| -> Result<()> {
        tokio::time::timeout(Duration::from_secs(12), async {
            loop {
                frame(&ctx, textures, &assets, &doc, view);
                if textures.settled() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(4)).await;
            }
        })
        .await?;
        Ok(())
    };
    wait(&mut textures, view).await?;
    let preview = textures.get(image.digest()).unwrap();
    let reads = textures.requests();
    for zoom in [0.25, 0.45, 0.8, 1.] {
        view.zoom = zoom;
        frame(&ctx, &mut textures, &assets, &doc, view);
        assert_eq!(textures.get(image.digest()), Some(preview));
        assert_eq!(textures.requests(), reads);
    }
    wait(&mut textures, view).await?;
    assert_eq!(textures.bytes(), (1280 * 720 + 256 * 144) * 4);
    assert_eq!(textures.source_decodes(), 1);
    assert_ne!(textures.get(image.digest()), Some(preview));
    Ok(())
}

/// Sweep from a fitted square contact sheet into several distant screenshots
/// and back without pausing over them. A fully loaded thumbnail must stay
/// drawable while a higher resolution is on its way.
async fn measure_transitions(
    assets: &CanvasAssets,
    doc: &CanvasDocument,
    fitted: CanvasViewport,
    mut textures: CanvasTextures,
) -> Result<()> {
    let ctx = Context::default();
    let timeout = Instant::now() + Duration::from_secs(90);
    loop {
        frame(&ctx, &mut textures, assets, doc, fitted);
        if textures.settled() {
            break;
        }
        ensure!(Instant::now() < timeout, "Initial image load stalled");
        tokio::time::sleep(Duration::from_millis(3)).await;
    }
    let initial = textures.requests();
    let mut frames = Vec::new();
    let mut missing = 0;
    let mut bytes = 0;
    let mut max_upload = 0;
    let mut peak = textures.bytes();
    let mut draw = |textures: &mut CanvasTextures, view: CanvasViewport| {
        let (duration, submitted, _) = frame(&ctx, textures, assets, doc, view);
        bytes += submitted;
        max_upload = max_upload.max(submitted);
        peak = peak.max(textures.bytes());
        frames.push(duration);
        let visible = view.bounds();
        if doc
            .drawing()
            .elements
            .iter()
            .filter(|item| item.visible_bounds().intersects(visible))
            .filter_map(|item| doc.scene().asset(item.file_id.as_deref()?)?.digest())
            .any(|key| textures.get(key).is_none())
        {
            missing += 1;
        }
    };
    let cells = &doc.drawing().elements;
    let columns = cells.len().isqrt();
    for (column, row) in [
        (0, 0),
        (columns - 1, columns - 1),
        (columns * 3 / 8, columns * 5 / 8),
        (columns * 6 / 8, columns / 8),
    ] {
        let [cx, cy] = cells[row * columns + column].bounds.center();
        for i in 0..=28 {
            let t = f64::from(14 - i32::abs(i - 14)) / 14.;
            // Simulate a pinch centered on a different cell each time.
            let zoom = fitted.zoom.powf(1. - t);
            let mut view = fitted;
            view.zoom_at(fitted.screen([cx, cy]), zoom / fitted.zoom);
            draw(&mut textures, view);
            tokio::time::sleep(Duration::from_millis(7)).await;
        }
    }
    let settle = Instant::now();
    while !textures.settled() {
        ensure!(
            Instant::now() < timeout,
            "Image queue stalled after zooming"
        );
        tokio::time::sleep(Duration::from_millis(4)).await;
        draw(&mut textures, fitted);
    }
    let settle_ms = settle.elapsed().as_secs_f64() * 1000.;
    let p95 = percentile(&mut frames, 95);
    let max = percentile(&mut frames, 100);
    println!(
        "CTCANVAS transition_frames={} reads={} decodes={} submitted_mib={:.3} largest_frame_mib={:.3} peak_resident_mib={:.3} missing_frames={missing} settle_ms={settle_ms:.2} frame_p95_ms={p95:.3} frame_max_ms={max:.3}",
        frames.len(),
        textures.requests() - initial,
        textures.source_decodes(),
        bytes as f64 / MIB,
        max_upload as f64 / MIB,
        peak as f64 / MIB
    );
    assert!(
        doc.drawing()
            .elements
            .iter()
            .filter_map(|item| doc.scene().asset(item.file_id.as_deref()?)?.digest())
            .all(|key| textures.error(key).is_none())
    );
    assert_eq!(missing, 0, "A visible preview was evicted during a gesture");
    assert_eq!(
        textures.requests(),
        initial,
        "Rapid zoom scheduled obsolete reads"
    );
    assert_eq!(bytes, 0, "Rapid zoom uploaded obsolete detail");
    assert!(peak <= CanvasTextures::BUDGET);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Synthetic 4K paste and draw benchmark. See docs/native-canvas.md."]
async fn distinct_4k_screenshots() -> Result<()> {
    measure_grids(&[1, 16, 64], screenshot).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Extended 256-image 4K canvas stress run, including cold portable import."]
async fn large_4k_contact_sheet() -> Result<()> {
    measure_grids(&[1, 16, 64, 256], screenshot).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Up to 32 × 32 distinct 4K screenshots. Allow several minutes and 5 GiB of scratch space."]
async fn thousand_4k_screenshots() -> Result<()> {
    measure_grids(&[1, 16, 64, 256, 1024], screenshot).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Up to 32 × 32 full-color 4K screenshots. Allow several minutes and 12 GiB of scratch space."]
async fn thousand_full_color_4k_screenshots() -> Result<()> {
    measure_grids(&[1, 16, 64, 256, 1024], full_color_screenshot).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Distinct full-color 4K dashboards with dithered heat maps."]
async fn full_color_4k_screenshots() -> Result<()> {
    measure_grids(&[1, 16, 64], full_color_screenshot).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Extended full-color 4K stress run, including portable import."]
async fn full_color_4k_contact_sheet() -> Result<()> {
    measure_grids(&[1, 16, 64, 256], full_color_screenshot).await
}

async fn measure_grid_views(
    assets: &CanvasAssets,
    doc: &CanvasDocument,
    mut view: CanvasViewport,
    cache: fn() -> CanvasTextures,
) -> Result<CanvasViewport> {
    let count = doc.drawing().elements.len();
    let (reads, decodes, _) = measure(assets, doc, view, "detail", 1., cache()).await?;
    assert_eq!((reads, decodes), (2, 1));
    view.zoom = 0.25;
    let (reads, decodes, _) = measure(assets, doc, view, "quarter", 1., cache()).await?;
    assert_eq!(decodes, 0, "25% should use the cached 1024-pixel level");
    assert_eq!(reads, if count == 1 { 2 } else { 8 });
    view.fit(doc.drawing().bounds().unwrap(), false);
    let (reads, decodes, _) = measure(assets, doc, view, "fit", 1., cache()).await?;
    assert_eq!(reads, if count == 1 { 2 } else { count as u64 });
    if count > 1 {
        assert_eq!(
            decodes, 0,
            "Full canvas should only need cached preview levels"
        );
        let (_, at_double_scale, _) = measure(assets, doc, view, "fit", 2., cache()).await?;
        assert_eq!(at_double_scale, 0);
        if count >= 64 {
            measure_transitions(assets, doc, view, cache()).await?;
            // The intersection of four screenshots would cost over
            // 126 MiB at native resolution, before staging any upgrades.
            let junction = CanvasViewport {
                center: [1968., 1128.],
                zoom: 1.,
                ..view
            };
            let (reads, decodes, bytes) =
                measure(assets, doc, junction, "junction", 1., cache()).await?;
            assert_eq!((reads, decodes), (8, 4));
            assert!(bytes > 96 * 1024 * 1024 && bytes <= CanvasTextures::BUDGET);
        }
    }
    Ok(view)
}

/// Reuse a grid created by review-canvas.ps1. One process owns one trial.
/// No GUI profile defaults, asset imports or document mutations are needed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Replay one checked synthetic 4K grid with tools/measure-canvas-transfer.ps1 -ReplayViews."]
async fn replay_managed_grid() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasElementKind;
    use std::env::var;
    use std::path::PathBuf;

    let root = PathBuf::from(var("CT_CANVAS_GRID_PROFILE")?);
    ensure!(
        root.is_absolute() && root.is_dir(),
        "Expected a benchmark profile"
    );
    let store = CanvasStore::new(root.join("config").join("canvases"));
    let id = var("CT_CANVAS_GRID_ID")?.parse()?;
    let count: usize = var("CT_CANVAS_GRID_COUNT")?.parse()?;
    let individual: bool = var("CT_CANVAS_GRID_INDIVIDUAL")?.parse()?;
    let title = if count == 1 {
        "1 screenshot".to_owned()
    } else {
        format!("{count} screenshots")
    };
    let snapshot = store.open(id)?;
    let summary = &snapshot.summary;
    let doc = &snapshot.document;
    ensure!(
        matches!(count, 1 | 16 | 64 | 256 | 1024),
        "No replay layout for {count} images"
    );
    ensure!(
        summary.title.as_str() == title,
        "Expected the synthetic title for {count} images"
    );
    ensure!(
        summary.source.is_none(),
        "The replay grid must have no import source"
    );
    ensure!(
        summary.revision.number == 1 && summary.revision.scene == 1,
        "Expected the original grid revision and scene, found r{} and scene {}",
        summary.revision.number,
        summary.revision.scene,
    );
    ensure!(
        summary.revision.change == "Paste fixture",
        "Expected a paste fixture"
    );
    let items = &doc.drawing().elements;
    ensure!(
        summary.elements == count && items.len() == count,
        "Expected {count} screenshots, summary has {}, drawing has {}",
        summary.elements,
        items.len()
    );
    for (index, item) in items.iter().enumerate() {
        ensure!(
            item.kind == CanvasElementKind::Image,
            "Element {index} is not an image"
        );
        ensure!(
            item.bounds.width == WIDTH as f64 && item.bounds.height == HEIGHT as f64,
            "Expected {WIDTH} × {HEIGHT} pixels at element {index}, found {} × {}",
            item.bounds.width,
            item.bounds.height,
        );
    }
    let assets = store.assets();
    let cache = if individual {
        CanvasTextures::individual
    } else {
        CanvasTextures::default
    };
    println!("CTCANVAS replay={count} shared={}", u8::from(!individual));
    let view = CanvasViewport {
        center: [0., 0.],
        zoom: 1.,
        size: [1536., 864.],
    };
    measure_grid_views(&assets, doc, view, cache).await?;
    if count > 1 {
        // Same available area and DPI as the 980 × 650 CT review window.
        let mut compact = CanvasViewport {
            size: [584., 461.],
            ..view
        };
        compact.fit(doc.drawing().bounds().unwrap(), false);
        let (_, decodes, _) = measure(&assets, doc, compact, "compact", 2., cache()).await?;
        assert_eq!(decodes, 0);
    }
    assert_eq!(
        store.open(id)?.summary,
        *summary,
        "Replaying a grid changed it"
    );
    Ok(())
}

async fn measure_grids(
    counts: &[usize],
    generate: fn(usize) -> Result<CanvasRaster>,
) -> Result<()> {
    let dir = tempfile::tempdir()?;
    // An explicit, create-only review directory makes the identical test
    // drawings available to the real desktop CLI after the benchmark exits.
    let store = if let Some(root) = std::env::var_os("CT_CANVAS_BENCHMARK_PROFILE") {
        let root = std::path::PathBuf::from(root);
        std::fs::create_dir(&root)?;
        CanvasStore::new(root.join("config").join("canvases"))
    } else {
        CanvasStore::new(dir.path().to_owned())
    };
    let assets = store.assets();
    let mut images = Vec::new();
    let mut compressed = 0;
    let mut indexed = 0;
    let mut originals = HashSet::new();
    let mut paste_ms = Vec::new();
    let mut display_ms = Vec::new();
    for &count in counts {
        while images.len() < count {
            let raw = generate(images.len())?;
            let start = Instant::now();
            let input = CanvasImageInput::from(raw);
            {
                let pixels = input.preview(CanvasRaster::PASTE_SIDE);
                let preview = eframe::egui::ColorImage::from_rgba_unmultiplied(
                    pixels.size().map(|n| n as usize),
                    pixels.bytes(),
                );
                black_box(preview);
                display_ms.push(start.elapsed().as_secs_f64() * 1000.);
            }
            let image = input.save(&assets)?;
            paste_ms.push(start.elapsed().as_secs_f64() * 1000.);
            let encoded = assets.read(image.digest())?;
            compressed += encoded.len();
            // The PNG IHDR color type distinguishes indexed and full-color
            // input. Check source pixels outside the measured interval.
            ensure!(
                encoded.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
                    && matches!(encoded.get(25), Some(2 | 3 | 6)),
                "Expected a generated indexed or true-color PNG for image {}",
                images.len()
            );
            indexed += usize::from(encoded.get(25) == Some(&3));
            assert!(originals.insert(*image.digest()));
            if images.len() + 1 == count {
                let restored = CanvasRaster::decode(&encoded)?.0;
                assert_eq!(restored.size(), [WIDTH as u32, HEIGHT as u32]);
                ensure!(
                    restored.bytes() == generate(images.len())?.bytes(),
                    "Original screenshot pixels changed"
                );
            }
            images.push(image);
            if images.len().is_multiple_of(8) {
                println!("CTCANVAS prepared={}", images.len());
            }
        }
        let view = CanvasViewport {
            center: [0., 0.],
            size: [1536., 864.],
            zoom: 1.,
        };
        let title = if count == 1 {
            "1 screenshot".to_owned()
        } else {
            format!("{count} screenshots")
        };
        let base = store.create(title.parse()?, None, CanvasScene::blank()?)?;
        let mut doc = base.document.clone();
        let columns = count.isqrt();
        for (i, image) in images.iter().enumerate() {
            let location = [(i % columns) as f64 * 3936., (i / columns) as f64 * 2256.];
            doc = image.place(&doc, location, Some((WIDTH as f64).try_into()?))?;
        }
        doc.viewport = view;
        doc.viewport.fit(doc.drawing().bounds().unwrap(), false);
        doc.selection.clear();
        let fixture = store.commit(&base, doc, "Paste fixture")?;
        println!(
            "CTCANVAS sources={count} indexed={indexed} full_color={}",
            count - indexed
        );
        println!("CTCANVAS drawing={} count={count}", base.summary.id);
        let start = Instant::now();
        let doc = store.open(base.summary.id)?.document;
        let open = start.elapsed().as_secs_f64() * 1000.;
        let raw = count * WIDTH * HEIGHT * 4;
        let mut cache = 0;
        for file in std::fs::read_dir(assets.preview_directory())? {
            cache += file?.metadata()?.len();
        }
        let display50 = percentile(&mut display_ms, 50);
        let display95 = percentile(&mut display_ms, 95);
        let paste50 = percentile(&mut paste_ms, 50);
        let paste95 = percentile(&mut paste_ms, 95);
        println!(
            "CTCANVAS count={count} raw_mib={:.2} png_mib={:.2} mip_mib={:.2} preview_p50_ms={display50:.2} preview_p95_ms={display95:.2} paste_p50_ms={paste50:.2} paste_p95_ms={paste95:.2} open_ms={open:.2}",
            raw as f64 / MIB,
            compressed as f64 / MIB,
            cache as f64 / MIB
        );
        let view = measure_grid_views(&assets, &doc, view, CanvasTextures::default).await?;
        // Portable documents do not include a CT preview pyramid. Exercise
        // first paint in an empty destination, then a second open in a new
        // egui context that can use only the newly generated previews.
        // The transfer exercises one size at a time. Keep its temporary
        // library alive through the reopen, independent of the review profile.
        let transfer = tempfile::tempdir_in(dir.path())?;
        let portable = transfer.path().join("source.excalidraw");
        CancellationToken::new().with_scope(|scope| {
            store.export(&fixture, &portable, CanvasExportOptions::default(), &scope)
        })?;
        let other = CanvasStore::new(transfer.path().join("managed"));
        let size = portable.metadata()?.len();
        let started = Instant::now();
        let imported = other.import(&portable)?;
        println!(
            "CTCANVAS count={count} portable_mib={:.2} import_ms={:.2}",
            size as f64 / MIB,
            started.elapsed().as_secs_f64() * 1000.
        );
        let transferred = imported
            .document
            .drawing()
            .elements
            .iter()
            .filter_map(|item| {
                imported
                    .document
                    .scene()
                    .asset(item.file_id.as_deref()?)?
                    .digest()
                    .copied()
            })
            .collect::<HashSet<_>>();
        assert_eq!(
            transferred, originals,
            "Portable import changed the original files"
        );
        let destination = other.assets();
        assert!(!destination.preview_directory().exists());
        let (reads, decodes, _) = measure(
            &destination,
            &imported.document,
            view,
            "portable-first",
            1.,
            CanvasTextures::default(),
        )
        .await?;
        assert_eq!((reads, decodes), (count as u64, count as u64));
        let started = Instant::now();
        let reopened = other.open(imported.summary.id)?;
        println!(
            "CTCANVAS count={count} managed_reopen_ms={:.2}",
            started.elapsed().as_secs_f64() * 1000.
        );
        let (_, decodes, _) = measure(
            &destination,
            &reopened.document,
            view,
            "portable-reopen",
            1.,
            CanvasTextures::default(),
        )
        .await?;
        assert_eq!(
            decodes,
            u64::from(count == 1),
            "Only the 1-image fit exceeds the cached 1024px level"
        );
    }
    Ok(())
}

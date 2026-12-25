use super::*;
use crate::CanvasStore;

#[test]
fn preview_workers_budget_actual_source_pixels_and_reuse_verified_levels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let source = CanvasRaster::from_rgba(800, 600, [32, 78, 225, 255].repeat(800 * 600))?;
    let encoded = source.png()?;
    let required = source.bytes().len() + encoded.len();
    let digest = assets.store(&encoded)?;
    // A 32px thumbnail of a large source still requires a full first decode.
    assert!(
        assets
            .preview_with_budget(&digest, 32, required - 1)?
            .is_none()
    );
    assert!(!assets.preview_path(&digest).exists());
    let first = assets.preview_with_budget(&digest, 32, required)?.unwrap();
    assert!(first.decoded_source);
    assert_eq!(first.original, Some([800, 600]));
    let cached = assets.preview_with_budget(&digest, 32, 0)?.unwrap();
    assert!(!cached.decoded_source);
    assert_eq!(cached.pixels.bytes(), first.pixels.bytes());

    let path = assets.preview_path(&digest);
    fs::write(&path, b"broken preview")?;
    assert!(
        assets
            .preview_with_budget(&digest, 32, required)?
            .unwrap()
            .decoded_source
    );
    assert!(CanvasPyramid::read(&path, 32)?.is_some());
    fs::write(&path, b"broken again")?;
    let mut modified = encoded;
    *modified.last_mut().unwrap() ^= 1;
    fs::write(assets.path(&digest), modified)?;
    let error = assets
        .preview_with_budget(&digest, 32, required)
        .err()
        .unwrap();
    assert!(error.to_string().contains("integrity"));
    let unknown = assets.store(b"unknown format")?;
    assert!(
        assets
            .preview_with_budget(&unknown, 32, required)?
            .is_none()
    );
    assert!(assets.first_raster(&unknown, false, 32).is_err());
    Ok(())
}

#[test]
fn indexed_preview_distinguishes_bad_chunks_from_a_short_probe() -> Result<()> {
    use png::Encoder;

    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, 128, 96);
    encoder.set_color(ColorType::Indexed);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_palette([160, 23, 42].as_slice());
    encoder.add_text_chunk("description".to_owned(), "test".repeat(8192))?;
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&vec![0; 128 * 96])?;
    writer.finish()?;
    let cost = bytes.len() + 128 * 96 * 4;
    let digest = assets.store(&bytes)?;
    // The 8 KiB prefix doesn't reach image data. Leave it for an ordinary
    // worker, which must be able to complete the decode.
    assert!(assets.preview_with_budget(&digest, 32, cost)?.is_none());
    let level = assets.first_raster(&digest, false, 32)?;
    assert_eq!(&level.pixels.bytes()[..4], &[160, 23, 42, 255]);

    let index = bytes.windows(4).position(|chunk| chunk == b"PLTE").unwrap();
    bytes[index + 4] ^= 1;
    let damaged = assets.store(&bytes)?;
    assert!(assets.preview_with_budget(&damaged, 32, cost).is_err());
    assert!(assets.first_raster(&damaged, false, 32).is_err());
    Ok(())
}

#[test]
fn first_indexed_preview_fits_one_rgba_buffer_and_the_encoded_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let image = CanvasRaster::from_rgba(1536, 64, [42, 75, 210, 188].repeat(1536 * 64))?;
    let png = image.png()?;
    assert!(CanvasPngPalette::decode(&png, image::Limits::default())?.is_some());
    let digest = assets.store(&png)?;
    let cost = image.bytes().len() + png.len();
    assert!(assets.preview_with_budget(&digest, 64, cost - 1)?.is_none());
    let first = assets.preview_with_budget(&digest, 64, cost)?.unwrap();
    assert!(first.decoded_source);
    let cached = assets.preview_with_budget(&digest, 64, 0)?.unwrap();
    assert!(!cached.decoded_source);
    assert_eq!(first.pixels.bytes(), cached.pixels.bytes());
    assert!(
        cached
            .pixels
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p == &[42, 75, 210, 188])
    );
    Ok(())
}

#[test]
fn mip_levels_keep_aspect_and_distinguish_full_resolution_images() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    for (w, h) in [
        (1001, 678),
        (65, 297),
        (8, 6),
        (378, 424),
        (37, 1),
        (512, 512),
        (513, 341),
        (800, 600),
        (1024, 768),
        (64, 512),
        (1, 513),
    ] {
        let color = [45, 76, 189, 255];
        let pixels = CanvasRaster::from_rgba(w, h, color.repeat((w * h) as usize))?;
        let digest = assets.store(&pixels.png()?)?;
        let large = assets.raster(&digest, false, 1024)?;
        assert!(large.decoded_source);
        assert_eq!(large.pixels.bytes(), pixels.bytes());
        let first = CanvasRaster::dimensions([w, h], 512);
        let preview = assets.first_raster(&digest, false, 1024)?;
        assert!(!preview.decoded_source);
        assert_eq!(preview.pixels.size(), first);
        assert_eq!(preview.side, if w.max(h) <= 512 { 1024 } else { 512 });
        assert_eq!(preview.original, Some([w, h]));
        assert_eq!(preview.native(), w.max(h) <= 512);
        let stored = CanvasPyramid::read(&assets.preview_path(&digest), 1024)?;
        assert_eq!(stored.is_some(), w.max(h) <= 512);
        let full = assets.raster(&digest, false, 1024)?;
        assert_eq!(full.decoded_source, w.max(h) > 512);
        assert!(full.native());
        assert_eq!(full.pixels.bytes(), pixels.bytes());
        for side in [512, 256, 128, 64, 32] {
            let image = CanvasPyramid::read(&assets.preview_path(&digest), side)?
                .unwrap()
                .pixels;
            assert_eq!(image.size(), CanvasRaster::dimensions(first, side));
            assert!(image.bytes().as_chunks::<4>().0.iter().all(|p| *p == color));
        }
        fs::write(assets.preview_path(&digest), b"truncated")?;
        assert_eq!(
            assets.raster(&digest, false, 64)?.pixels.size(),
            CanvasRaster::dimensions(first, 64)
        );
        assert!(CanvasPyramid::read(&assets.preview_path(&digest), 32)?.is_some());
    }
    Ok(())
}

#[test]
fn a_missing_detail_is_rebuilt_from_the_original_on_demand() -> Result<()> {
    use crate::CanvasImage;
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let mut bytes = [16, 75, 91, 255].repeat(1920 * 1080);
    bytes[..1920 * 4].fill(0);
    let image = CanvasRaster::from_rgba(1920, 1080, bytes)?;
    let stored = CanvasImage::paste(&assets, &image)?;
    let digest = stored.digest();
    let original = assets.read(digest)?;
    let preview = assets.first_raster(digest, false, 1024)?;
    assert_eq!(preview.pixels.size(), [512, 288]);
    assert!(!preview.decoded_source);
    let detail = assets.raster(digest, false, 1024)?;
    assert!(!detail.decoded_source);
    assert_eq!(detail.pixels.size(), [1024, 576]);
    assert_eq!(detail.pixels.bytes(), image.shrink(1024).bytes());
    let path = assets.preview_path(digest);
    let partial = CanvasPyramid {
        original: image.size(),
        preview: preview.pixels,
        detail: None,
    };
    partial.write(&path, true)?;
    assert!(!assets.raster(digest, false, 128)?.decoded_source);
    assert!(assets.raster(digest, false, 1024)?.decoded_source);
    let repaired = assets.raster(digest, false, 1024)?;
    assert!(!repaired.decoded_source);
    assert_eq!(detail.pixels.bytes(), repaired.pixels.bytes());
    assert_eq!(assets.read(digest)?, original);
    assert_eq!(CanvasRaster::decode(&original)?.0.bytes(), image.bytes());
    Ok(())
}

#[test]
fn unavailable_preview_cache_still_allows_a_durable_paste_and_portable_export() -> Result<()> {
    use crate::CanvasImage;
    use crate::CanvasScene;
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let assets = store.assets();
    fs::create_dir_all(&assets.directory)?;
    let occupied = assets.preview_directory();
    fs::write(&occupied, b"unrelated contents")?;
    let source = CanvasRaster::from_rgba(1280, 720, [8, 35, 110, 192].repeat(1280 * 720))?;
    let image = CanvasImage::paste(&assets, &source)?;
    let blank = store.create("No derived cache".parse()?, None, CanvasScene::blank()?)?;
    let placed = image.insert(&store, &blank, None, None, None)?;
    let reopened = store.open(placed.summary.id)?;
    let digest = image.digest();
    let preview = assets.first_raster(digest, false, 128)?;
    assert!(preview.decoded_source);
    assert_eq!(preview.pixels.size(), [128, 72]);
    let level = assets.raster(digest, false, 1024)?;
    assert_eq!(level.pixels.size(), [1024, 576]);
    assert_eq!(assets.read(digest)?, source.png()?);
    let exported = reopened.document.scene().excalidraw_json(&assets)?;
    let imported = CanvasScene::import_excalidraw(&exported, &assets)?;
    assert_eq!(imported, *reopened.document.scene());
    assert_eq!(fs::read(&occupied)?, b"unrelated contents");
    Ok(())
}

#[test]
fn simultaneous_publication_and_repair_keep_a_single_verified_source() -> Result<()> {
    use crate::CanvasImage;
    use std::sync::Barrier;
    use std::thread;
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let pixels = CanvasRaster::from_rgba(1088, 256, [25, 200, 84, 192].repeat(1088 * 256))?;
    let bytes = pixels.png()?;
    let digest = CanvasAssetDigest::of(&bytes);
    let barrier = Barrier::new(4);
    for round in 0..2 {
        if round == 1 {
            fs::write(assets.preview_path(&digest), b"damaged derived file")?;
        }
        thread::scope(|scope| {
            let barrier = &barrier;
            let assets = &assets;
            let pixels = &pixels;
            let jobs = (0..4)
                .map(|i| {
                    scope.spawn(move || {
                        barrier.wait();
                        if round == 0 {
                            let image = CanvasImage::paste(assets, pixels)?;
                            assert_eq!(*image.digest(), digest);
                        } else {
                            let level = if i % 2 == 0 {
                                assets.first_raster(&digest, false, 1024)?
                            } else {
                                assets.raster(&digest, false, 64)?
                            };
                            assert_eq!(&level.pixels.bytes()[..4], &[25, 200, 84, 192]);
                        }
                        eyre::Ok(())
                    })
                })
                .collect::<Vec<_>>();
            for job in jobs {
                job.join().unwrap()?;
            }
            eyre::Ok(())
        })?;
        assert_eq!(assets.read(&digest)?, bytes);
        for side in [32, 128, 512, 1024] {
            let level = assets.raster(&digest, false, side)?;
            assert!(!level.decoded_source);
            assert_eq!(level.pixels.size()[0], side);
        }
    }
    Ok(())
}

#[test]
fn a_high_resolution_first_request_heals_damaged_previews() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let image = CanvasRaster::from_rgba(1920, 1080, [64, 40, 220, 255].repeat(1920 * 1080))?;
    let raw = image.png()?;
    let digest = assets.store(&raw)?;
    assets.prepare_preview(&digest, &image);
    let path = assets.preview_path(&digest);
    let good = fs::read(&path)?;
    let mut dimensions = good.clone();
    dimensions[9] ^= 1;
    let mut pixels = good.clone();
    pixels[100] ^= 1;
    for damaged in [b"truncated".to_vec(), dimensions, pixels] {
        fs::write(&path, damaged)?;
        let first = assets.first_raster(&digest, false, 4096)?;
        assert!(first.decoded_source);
        assert!(first.native());
        assert_eq!(first.pixels.bytes(), image.bytes());
        let repaired = assets.first_raster(&digest, false, 4096)?;
        assert!(!repaired.decoded_source);
        assert_eq!(repaired.pixels.size(), [512, 288]);
        assert_eq!(repaired.original, Some([1920, 1080]));
        assert!(!assets.raster(&digest, false, 1024)?.decoded_source);
        assert_eq!(assets.read(&digest)?, raw);
    }
    Ok(())
}

#[test]
fn old_previews_are_untouched_when_a_new_reader_builds_its_levels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let image = CanvasRaster::from_rgba(12, 6, [190, 32, 30, 255].repeat(12 * 6))?;
    let raw = image.png()?;
    let digest = assets.store(&raw)?;
    let old = assets.directory.join("mip-v1");
    fs::create_dir_all(&old)?;
    let path = old.join(digest.to_string());
    let mut legacy = b"CTMIP001".to_vec();
    for dimension in image.size() {
        legacy.extend(dimension.to_le_bytes());
    }
    legacy.extend(image.bytes());
    fs::write(&path, &legacy)?;
    assert!(assets.first_raster(&digest, false, 2048)?.decoded_source);
    let preview = assets.first_raster(&digest, false, 2048)?;
    assert!(!preview.decoded_source);
    assert!(preview.native());
    assert_eq!(preview.pixels.bytes(), image.bytes());
    assert_eq!(fs::read(path)?, legacy);
    assert_eq!(assets.read(&digest)?, raw);
    Ok(())
}

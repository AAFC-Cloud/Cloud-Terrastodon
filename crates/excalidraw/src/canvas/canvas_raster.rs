use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasImageLevel;
use super::CanvasImageMime;
use super::canvas_pyramid::CanvasPyramid;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use image::ExtendedColorType;
use image::ImageEncoder;
use image::ImageFormat;
use image::ImageReader;
use image::RgbaImage;
use image::codecs::png::CompressionType;
use image::codecs::png::FilterType;
use image::codecs::png::PngEncoder;
use resvg::tiny_skia::Pixmap;
use resvg::tiny_skia::Transform;
use resvg::usvg;
use std::fs;
use std::io::Cursor;
use std::io::ErrorKind;
use std::path::PathBuf;

/// An unpremultiplied RGBA raster owned by an image worker. Pixels are consumed
/// by the texture upload and never retained in the undo stack.
pub struct CanvasRaster {
    pixels: RgbaImage,
}

impl CanvasRaster {
    /// One on-disk mip pyramid per unique raster. The first 512-pixel level
    /// and its smaller levels together cost <1.34 MiB even for a square image.
    pub const PREVIEW_SIDE: u32 = 512;
    /// Maximum edge of the provisional preview shown before saving.
    pub const PASTE_SIDE: u32 = 256;

    pub fn from_rgba(width: u32, height: u32, bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            width > 0
                && height > 0
                && u64::from(width) * u64::from(height) == (bytes.len() / 4) as u64
                && bytes.len().is_multiple_of(4),
            "Invalid RGBA clipboard dimensions"
        );
        Ok(Self {
            pixels: RgbaImage::from_raw(width, height, bytes)
                .ok_or_else(|| eyre!("Invalid RGBA pixel buffer"))?,
        })
    }

    pub fn size(&self) -> [u32; 2] {
        [self.pixels.width(), self.pixels.height()]
    }

    pub fn bytes(&self) -> &[u8] {
        self.pixels.as_raw()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.pixels.into_raw()
    }

    pub fn png(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let [w, h] = self.size();
        PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::Sub)
            .write_image(self.bytes(), w, h, ExtendedColorType::Rgba8)?;
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<(Self, CanvasImageMime)> {
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let mime = match reader.format() {
            Some(ImageFormat::Png) => CanvasImageMime::Png,
            Some(ImageFormat::Jpeg) => CanvasImageMime::Jpeg,
            _ => return Err(eyre!("Choose a PNG or JPEG image")),
        };
        let pixels = reader
            .decode()
            .wrap_err("Decoding canvas image")?
            .into_rgba8();
        Ok((Self { pixels }, mime))
    }

    pub(super) fn tree(svg: &[u8]) -> Result<usvg::Tree> {
        // In particular, the default usvg string resolver may read local
        // paths. Canvas files and embedded SVGs are not filesystem authority.
        let options = usvg::Options {
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_string: Box::new(|_, _| None),
                resolve_data: Box::new(|_, _, _| None),
            },
            ..Default::default()
        };
        Ok(usvg::Tree::from_str(std::str::from_utf8(svg)?, &options)?)
    }

    pub(super) fn svg_dimensions(tree: &usvg::Tree, long_side: u32) -> ([u32; 2], f32) {
        let size = tree.size();
        let scale = long_side as f32 / size.width().max(size.height());
        let dimensions = [size.width(), size.height()].map(|n| (n * scale).round().max(1.) as u32);
        (dimensions, scale)
    }

    pub fn svg(svg: &[u8], long_side: u32) -> Result<Self> {
        ensure!(long_side > 0, "Choose a positive raster size");
        let tree = Self::tree(svg)?;
        let ([w, h], scale) = Self::svg_dimensions(&tree, long_side);
        let mut pixmap = Pixmap::new(w, h).ok_or_else(|| eyre!("Could not allocate SVG raster"))?;
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let mut rgba = pixmap.take();
        Self::unpremultiply(&mut rgba);
        Self::from_rgba(w, h, rgba)
    }

    pub(super) fn unpremultiply(rgba: &mut [u8]) {
        for px in rgba.as_chunks_mut::<4>().0 {
            if !matches!(px[3], 0 | 255) {
                let alpha = u32::from(px[3]);
                for value in &mut px[..3] {
                    *value = ((u32::from(*value) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }

    pub(super) fn crop(self, [[u, v], [r, t]]: [[f64; 2]; 2]) -> Self {
        let [w, h] = self.size();
        let range = |a: f64, b: f64, n: u32| {
            let x = ((a.min(b) * f64::from(n)).round() as u32).min(n - 1);
            let end = ((a.max(b) * f64::from(n)).round() as u32).clamp(x + 1, n);
            (x, end - x)
        };
        let (left, width) = range(u, r, w);
        let (top, height) = range(v, t, h);
        if w == width && h == height {
            return self;
        }
        Self {
            pixels: image::imageops::crop_imm(&self.pixels, left, top, width, height).to_image(),
        }
    }

    pub(super) fn dimensions([width, height]: [u32; 2], side: u32) -> [u32; 2] {
        let longest = width.max(height);
        if longest <= side {
            return [width, height];
        }
        let scaled = |n: u32| {
            ((u64::from(n) * u64::from(side) + u64::from(longest / 2)) / u64::from(longest)).max(1)
                as u32
        };
        [scaled(width), scaled(height)]
    }

    /// Downsample directly from RGBA rows. Each source pixel contributes
    /// once. Weight RGB by coverage to keep transparent screenshot edges
    /// from leaking their hidden colors into opaque neighbors.
    pub(super) fn reduce(&self, [width, height]: [u32; 2]) -> Self {
        if self.size() == [width, height] {
            return Self {
                pixels: self.pixels.clone(),
            };
        }
        let [w, h] = self.size().map(|n| n as usize);
        let source = self.bytes().as_chunks::<4>().0;
        let mut image = RgbaImage::new(width, height);
        let dest = image.as_flat_samples_mut().samples.as_chunks_mut::<4>().0;
        let (width, height) = (width as usize, height as usize);
        // The maximum width of a row is limited by allocation, but the
        // product of two widths need not fit into usize on 32-bit targets.
        let edges = |n: usize, size: usize| {
            (0..=n)
                .map(|i| ((i as u64 * size as u64) / n as u64) as usize)
                .collect::<Vec<_>>()
        };
        let horizontal = edges(width, w);
        let vertical = edges(height, h);
        for (row, y) in dest.chunks_exact_mut(width).zip(vertical.windows(2)) {
            for (pixel, x) in row.iter_mut().zip(horizontal.windows(2)) {
                let count = ((y[1] - y[0]) * (x[1] - x[0])) as u64;
                let (mut red, mut green, mut blue, mut alpha) = (0u64, 0u64, 0u64, 0u64);
                for sy in y[0]..y[1] {
                    for &[r, g, b, a] in &source[sy * w + x[0]..sy * w + x[1]] {
                        let a = u64::from(a);
                        red += u64::from(r) * a;
                        green += u64::from(g) * a;
                        blue += u64::from(b) * a;
                        alpha += a;
                    }
                }
                if alpha != 0 {
                    let channel = |total: u64| ((total + alpha / 2) / alpha) as u8;
                    *pixel = [
                        channel(red),
                        channel(green),
                        channel(blue),
                        ((alpha + count / 2) / count) as u8,
                    ];
                }
            }
        }
        Self { pixels: image }
    }

    pub(super) fn shrink(&self, side: u32) -> Self {
        self.reduce(Self::dimensions(self.size(), side))
    }

    /// A provisional clipboard image, replaced by a coverage-filtered mip at
    /// commit. Sample nine positions per block so first feedback is bounded
    /// by the screen preview dimensions even for very large input rasters.
    pub(super) fn paste_preview(&self) -> Self {
        const SIDE: u32 = CanvasRaster::PASTE_SIDE;
        let [w, h] = self.size();
        if w.max(h) <= SIDE * 3 {
            return self.shrink(SIDE);
        }
        let [width, height] = Self::dimensions([w, h], SIDE);
        let positions = |count: u32, source: u32| {
            (0..count).map(move |i| {
                [1, 3, 5].map(|offset| {
                    (u64::from(i * 6 + offset) * u64::from(source) / u64::from(count * 6)) as usize
                })
            })
        };
        let columns: Vec<_> = positions(width, w).collect();
        let src = self.bytes().as_chunks::<4>().0;
        let mut output = RgbaImage::new(width, height);
        let dest = output.as_flat_samples_mut().samples.as_chunks_mut::<4>().0;
        for (row, ys) in dest
            .chunks_exact_mut(width as usize)
            .zip(positions(height, h))
        {
            for (pixel, xs) in row.iter_mut().zip(&columns) {
                let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
                for y in ys {
                    for &x in xs {
                        let [red, green, blue, alpha] = src[y * w as usize + x];
                        let alpha = u32::from(alpha);
                        a += alpha;
                        r += u32::from(red) * alpha;
                        g += u32::from(green) * alpha;
                        b += u32::from(blue) * alpha;
                    }
                }
                if a > 0 {
                    let channel = |sum: u32| ((sum + a / 2) / a) as u8;
                    *pixel = [channel(r), channel(g), channel(b), ((a + 4) / 9) as u8];
                }
            }
        }
        Self { pixels: output }
    }

    pub fn downsample(self, side: u32) -> Self {
        if self.size().into_iter().all(|n| n <= side) {
            self
        } else {
            self.shrink(side.max(1))
        }
    }
}

impl CanvasAssets {
    fn preview_path(&self, digest: &CanvasAssetDigest) -> PathBuf {
        self.directory.join("mip-v1").join(digest.to_string())
    }

    /// Never block access to a verified original because its disposable
    /// acceleration cache is unavailable. Initial publication is create-only.
    fn cache_levels(&self, digest: &CanvasAssetDigest, levels: &CanvasPyramid, repair: bool) {
        let path = self.preview_path(digest);
        let result = fs::create_dir_all(self.directory.join("mip-v1"))
            .wrap_err("Creating canvas preview directory")
            .and_then(|()| levels.write(&path, repair));
        if let Err(error) = result {
            if !repair
                && error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == ErrorKind::AlreadyExists)
                && path.is_file()
            {
                return;
            }
            tracing::warn!(%digest, error = %format_args!("{error:#}"), "Using the original image without a persistent preview");
        }
    }

    /// On paste, compute reduced levels from the clipboard pixels before they
    /// are released. A first zoomed-out frame need not decode the new PNG.
    pub(super) fn prepare_preview(&self, digest: &CanvasAssetDigest, image: &CanvasRaster) {
        if !self.preview_path(digest).is_file() {
            self.cache_levels(digest, &CanvasPyramid::new(image), false);
        }
    }

    /// A missing file can race another first-time writer. Only an existing,
    /// unreadable level warrants a repair after the source has been verified.
    fn cached_level(&self, digest: &CanvasAssetDigest, side: u32) -> Result<Option<CanvasRaster>> {
        match CanvasPyramid::read(&self.preview_path(digest), side) {
            Ok(level) => Ok(Some(level)),
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == ErrorKind::NotFound) =>
            {
                Ok(None)
            }
            Err(error) => {
                tracing::debug!(%digest, side, error = %format_args!("{error:#}"), "Canvas preview unavailable, falling back to the original");
                Err(error)
            }
        }
    }

    /// First paint of a large screenshot uses the existing 512-pixel level.
    /// An imported image with no previews takes a single source decode instead.
    pub fn first_raster(
        &self,
        digest: &CanvasAssetDigest,
        is_svg: bool,
        side: u32,
    ) -> Result<CanvasImageLevel> {
        let preview = CanvasRaster::PREVIEW_SIDE;
        if !is_svg
            && side > preview
            && side.is_power_of_two()
            && let Ok(Some(pixels)) = self.cached_level(digest, preview)
        {
            let complete = pixels.size().into_iter().all(|n| n < preview);
            return Ok(CanvasImageLevel {
                side: if complete { side } else { preview },
                pixels,
                decoded_source: false,
            });
        }
        self.raster(digest, is_svg, side)
    }

    /// Called only by background workers. Zoomed-out requests seek directly
    /// to one level without decoding the source or reading other levels.
    pub fn raster(
        &self,
        digest: &CanvasAssetDigest,
        is_svg: bool,
        side: u32,
    ) -> Result<CanvasImageLevel> {
        ensure!(
            side > 0 && side.is_power_of_two(),
            "Expected a power-of-two image level"
        );
        if is_svg {
            return Ok(CanvasImageLevel {
                side,
                pixels: CanvasRaster::svg(&self.read(digest)?, side)?,
                decoded_source: true,
            });
        }
        let mut repair = false;
        if side <= CanvasPyramid::DETAIL_SIDE {
            match self.cached_level(digest, side) {
                Ok(Some(raster)) => {
                    return Ok(CanvasImageLevel {
                        side,
                        pixels: raster.downsample(side),
                        decoded_source: false,
                    });
                }
                Ok(None) => {}
                Err(_) => repair = true,
            }
        }
        let (image, _) = CanvasRaster::decode(&self.read(digest)?)?;
        let pixels = if side <= CanvasRaster::PREVIEW_SIDE
            || (side == CanvasPyramid::DETAIL_SIDE && image.size().into_iter().any(|n| n > side))
        {
            // Missing, truncated or older pyramids heal from the verified
            // original only when the absent level is actually requested.
            let pyramid = CanvasPyramid::new(&image);
            self.cache_levels(digest, &pyramid, repair);
            if side == CanvasPyramid::DETAIL_SIDE {
                pyramid
                    .detail
                    .ok_or_else(|| eyre!("Missing canvas detail level"))?
            } else {
                pyramid.preview.downsample(side)
            }
        } else {
            self.prepare_preview(digest, &image);
            image.downsample(side)
        };
        Ok(CanvasImageLevel {
            side,
            pixels,
            decoded_source: true,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasStore;

    #[test]
    fn reduction_weights_transparency_and_keeps_partial_edge_blocks() -> Result<()> {
        let image =
            CanvasRaster::from_rgba(3, 1, vec![0, 100, 60, 255, 255, 20, 10, 0, 8, 18, 240, 255])?;
        let small = image.reduce([2, 1]);
        assert_eq!(small.bytes(), &[0, 100, 60, 255, 8, 18, 240, 128]);
        assert_eq!(image.reduce([1, 1]).bytes(), &[4, 59, 150, 170]);
        Ok(())
    }

    #[test]
    #[ignore = "Measure 4K preview costs and compare CPU image paths."]
    fn preview_costs() -> Result<()> {
        use std::hint::black_box;
        use std::time::Instant;
        let (w, h) = (3840, 2160);
        let mut raw = [235, 238, 242, 255].repeat(w * h);
        for (i, row) in raw.chunks_exact_mut(4 * w).enumerate() {
            for (j, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                if i < 90 || j < 550 {
                    *pixel = [38, 50, 71, 255];
                } else if i % 32 < 16 && j % 300 < 150 && (i + j * 5) % 29 < 26 {
                    *pixel = [i as u8, 80, 96, 255];
                }
            }
        }
        let image = CanvasRaster::from_rgba(w as u32, h as u32, raw)?;
        let clock = Instant::now();
        let ms = || clock.elapsed().as_secs_f64() * 1000.;
        for side in [512, 1024, 2048] {
            let [width, height] = CanvasRaster::dimensions(image.size(), side);
            let start = ms();
            black_box(image::imageops::thumbnail(&image.pixels, width, height));
            let reference = ms() - start;
            let start = ms();
            black_box(image.shrink(side));
            let reduced = ms() - start;
            println!("CTCANVAS side={side} thumbnail_ms={reference:.2} reduced_ms={reduced:.2}");
        }
        for filter in [FilterType::Sub, FilterType::Up] {
            let mut bytes = Vec::new();
            let start = ms();
            PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, filter).write_image(
                image.bytes(),
                w as u32,
                h as u32,
                ExtendedColorType::Rgba8,
            )?;
            let encoded = ms() - start;
            let start = ms();
            let (decoded, _) = CanvasRaster::decode(&bytes)?;
            let decoded_ms = ms() - start;
            assert_eq!(image.bytes(), decoded.bytes());
            println!(
                "CTCANVAS filter={filter:?} encode_ms={encoded:.2} decode_ms={decoded_ms:.2} bytes={}",
                bytes.len()
            );
        }
        Ok(())
    }

    #[test]
    fn mip_levels_keep_aspect_and_skip_decode_after_first_request() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let assets = CanvasStore::new(dir.path().to_owned()).assets();
        for (w, h) in [(1001, 678), (65, 297), (8, 6), (378, 424), (37, 1)] {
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
            assert_eq!(preview.side, if w.max(h) < 512 { 1024 } else { 512 });
            for side in [512, 256, 128, 64, 32] {
                let image = CanvasPyramid::read(&assets.preview_path(&digest), side)?;
                assert_eq!(image.size(), CanvasRaster::dimensions(first, side));
                assert!(image.bytes().as_chunks::<4>().0.iter().all(|p| *p == color));
            }
            fs::write(assets.preview_path(&digest), b"truncated")?;
            assert_eq!(
                assets.raster(&digest, false, 64)?.pixels.size(),
                CanvasRaster::dimensions([w, h], 64)
            );
            CanvasPyramid::read(&assets.preview_path(&digest), 32)?;
        }
        Ok(())
    }

    #[test]
    fn provisional_preview_samples_the_whole_image_without_bleeding_transparent_colors()
    -> Result<()> {
        let mut bytes = [255, 0, 0, 0].repeat(3840);
        bytes[..1920 * 4].copy_from_slice(&[8, 112, 216, 255].repeat(1920));
        let pixels = CanvasRaster::from_rgba(3840, 1, bytes)?;
        let preview = pixels.paste_preview();
        assert_eq!(preview.size(), [256, 1]);
        let row = preview.bytes().as_chunks::<4>().0;
        assert!(row[..128].iter().all(|v| *v == [8, 112, 216, 255]));
        assert!(row[128..].iter().all(|v| *v == [0; 4]));
        let tall =
            CanvasRaster::from_rgba(1, 2160, [28, 90, 82, 100].repeat(2160))?.paste_preview();
        assert_eq!(tall.size(), [1, 256]);
        assert!(
            tall.bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|v| *v == [28, 90, 82, 100])
        );
        Ok(())
    }

    #[test]
    fn cached_detail_reads_preserve_originals_and_older_pyramids_upgrade_on_demand() -> Result<()> {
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
        let legacy = CanvasPyramid {
            preview: preview.pixels,
            detail: None,
        };
        legacy.write(&path, true)?;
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
        let occupied = assets.directory.join("mip-v1");
        fs::write(&occupied, b"unrelated contents")?;
        let source = CanvasRaster::from_rgba(1280, 720, [8, 35, 110, 192].repeat(1280 * 720))?;
        let image = CanvasImage::paste(&assets, &source)?;
        let blank = store.create("No derived cache".into(), None, CanvasScene::blank()?)?;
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
    fn vector_rendering_ignores_external_files_and_preserves_transparency() -> Result<()> {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"
            xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="10">
            <path fill="blue" d="M0 0H10V10H0Z"/>
            <image xlink:href="file:///untrusted.png" x="10" y="0" width="10" height="10"/>
        </svg>"#;
        let image = CanvasRaster::svg(svg, 64)?;
        assert_eq!(image.size(), [64, 32]);
        assert_eq!(&image.bytes()[0..4], &[0, 0, 255, 255]);
        assert_eq!(&image.bytes()[252..256], &[0, 0, 0, 0]);
        Ok(())
    }
}

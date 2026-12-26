use super::CanvasAction;
use super::CanvasAssetDigest;
use super::CanvasDocument;
use super::CanvasImageLevel;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::canvas_png_palette::CanvasPngPalette;
use super::canvas_publish::publish_atomic;
use super::canvas_pyramid::CanvasPyramid;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use image::ImageReader;
use png::BitDepth;
use png::ColorType;
use png::Decoder;
use png::DecodingError;
use std::collections::HashMap;
use std::fs;
use std::fs::File;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Cursor;
use std::io::Error;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

/// Immutable, content-addressed original images shared by local revisions.
/// No imported file ID, URL or document path is used as a filename.
#[derive(Clone, Debug)]
pub struct CanvasAssets {
    pub directory: PathBuf,
}

impl CanvasAssets {
    /// Largest level supported by the local pyramid for fast scale changes.
    pub const MAX_CACHED_SIDE: u32 = CanvasPyramid::DETAIL_SIDE;

    /// Prepare a complete edit before entering the save deferral. This
    /// only reads originals selected by a crop, never other scene assets.
    pub fn prepare_edit(
        &self,
        document: &CanvasDocument,
        actions: &[CanvasAction],
        scope: Option<&CancellationScope>,
    ) -> Result<CanvasDocument> {
        let mut sizes = HashMap::new();
        document.apply_with_image_sizes(actions, |asset| {
            let digest = asset.digest().ok_or_else(|| eyre!("Missing image data"))?;
            if let Some(&size) = sizes.get(digest) {
                return Ok(size);
            }
            if let Some(scope) = scope {
                scope.bail_if_cancelled()?;
            }
            let bytes = self.read(digest)?;
            let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
            ensure!(
                reader.format().and_then(CanvasImageMime::raster).is_some(),
                "Unsupported raster image"
            );
            let (width, height) = reader.into_dimensions()?;
            let size = [width, height];
            sizes.insert(*digest, size);
            Ok(size)
        })
    }

    pub(super) fn path(&self, digest: &CanvasAssetDigest) -> PathBuf {
        self.directory.join(digest.to_string())
    }

    pub fn read(&self, digest: &CanvasAssetDigest) -> Result<Vec<u8>> {
        let bytes = fs::read(self.path(digest))
            .wrap_err_with(|| format!("Could not read original image {digest}"))?;
        Self::verified(digest, bytes)
    }

    fn verified(digest: &CanvasAssetDigest, bytes: Vec<u8>) -> Result<Vec<u8>> {
        ensure!(
            CanvasAssetDigest::of(&bytes) == *digest,
            "Original canvas image {digest} failed integrity verification"
        );
        Ok(bytes)
    }

    pub(super) fn store(&self, bytes: &[u8]) -> Result<CanvasAssetDigest> {
        let digest = CanvasAssetDigest::of(bytes);
        let path = self.path(&digest);
        fs::create_dir_all(&self.directory)?;
        if path.try_exists()? {
            self.read(&digest)?;
            return Ok(digest);
        }
        if let Err(error) = publish_atomic(&path, false, |file| {
            file.write_all(bytes)?;
            file.as_file().sync_all()?;
            Ok(())
        }) {
            if !error
                .downcast_ref::<Error>()
                .is_some_and(|e| e.kind() == ErrorKind::AlreadyExists)
            {
                return Err(error);
            }
            // A concurrent writer can only win with these exact bytes.
            self.read(&digest)?;
        }
        Ok(digest)
    }

    pub fn preview_directory(&self) -> PathBuf {
        self.directory.join(CanvasPyramid::DIRECTORY)
    }

    fn preview_path(&self, digest: &CanvasAssetDigest) -> PathBuf {
        self.preview_directory().join(digest.to_string())
    }

    /// Never block access to a verified original because its disposable
    /// acceleration cache is unavailable. Initial publication is create-only.
    fn cache_levels(&self, digest: &CanvasAssetDigest, levels: &CanvasPyramid, repair: bool) {
        let path = self.preview_path(digest);
        let result = fs::create_dir_all(self.preview_directory())
            .wrap_err("Creating canvas preview directory")
            .and_then(|()| levels.write(&path, repair));
        if let Err(error) = result {
            if !repair
                && error
                    .downcast_ref::<Error>()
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
    fn cached_level(
        &self,
        digest: &CanvasAssetDigest,
        side: u32,
    ) -> Result<Option<CanvasImageLevel>> {
        match CanvasPyramid::read(&self.preview_path(digest), side) {
            Ok(level) => Ok(level),
            Err(error)
                if error
                    .downcast_ref::<Error>()
                    .is_some_and(|e| e.kind() == ErrorKind::NotFound) =>
            {
                Ok(None)
            }
            Err(error) => {
                tracing::warn!(%digest, side, error = %format_args!("{error:#}"), "Canvas preview unavailable, falling back to the original");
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
        if !is_svg && side > preview && side.is_power_of_two() {
            match self.cached_level(digest, preview) {
                Ok(Some(mut level)) => {
                    if level.native() {
                        level.side = side;
                    }
                    return Ok(level);
                }
                Err(_) => return self.read_original(digest, side, true),
                Ok(None) => return self.read_original(digest, side, false),
            }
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
                original: None,
                decoded_source: true,
            });
        }
        if side <= CanvasPyramid::DETAIL_SIDE {
            match self.cached_level(digest, side) {
                Ok(Some(level)) => return Ok(level),
                Ok(None) => {}
                Err(_) => return self.read_original(digest, side, true),
            }
        }
        self.read_original(digest, side, false)
    }

    /// Extra preview workers may use a cached mip, or decode a PNG whose
    /// compressed and decoded buffers fit their allowance. The regular queue
    /// handles every other image. Never infer this cost from a displayed box.
    pub fn preview_with_budget(
        &self,
        digest: &CanvasAssetDigest,
        side: u32,
        allowance: usize,
    ) -> Result<Option<CanvasImageLevel>> {
        ensure!(
            side.is_power_of_two() && side <= CanvasRaster::PREVIEW_SIDE,
            "Expected a power-of-two preview level"
        );
        let repair = match self.cached_level(digest, side) {
            Ok(Some(level)) => return Ok(Some(level)),
            Ok(None) => false,
            Err(_) => true,
        };
        let file = File::open(self.path(digest))
            .wrap_err_with(|| format!("Could not read original image {digest}"))?;
        let len = file.metadata()?.len();
        if len > allowance as u64 {
            return Ok(None);
        }
        // Peek at the PNG header in the buffer that will serve this read.
        // A short read or unsupported format goes to the regular decoder.
        let mut reader = BufReader::new(file);
        let prefix = reader.fill_buf()?;
        let more = (prefix.len() as u64) < len;
        let mut decoder = Decoder::new(Cursor::new(prefix));
        let Ok(header) = decoder.read_header_info() else {
            return Ok(None);
        };
        let pixels = u64::from(header.width) * u64::from(header.height);
        // Direct RGBA and supported palettes only need the final buffer.
        // Check palette eligibility in the existing prefix before admitting
        // the smaller reservation. Never assume it from the color type.
        let per_pixel = match (header.color_type, header.bit_depth) {
            (_, BitDepth::Sixteen) => 12,
            (ColorType::Rgba, BitDepth::Eight) => 4,
            (ColorType::Indexed, BitDepth::Eight) => {
                if pixels.saturating_mul(4) > allowance as u64 - len {
                    return Ok(None);
                }
                decoder.set_ignore_text_chunk(true);
                decoder.set_ignore_iccp_chunk(true);
                match decoder.read_info() {
                    Ok(r) if CanvasPngPalette::read(r.info()).is_some() => 4,
                    Ok(_) => 8,
                    // An ancillary chunk can push the first IDAT outside
                    // the probe. Only that case warrants a full retry.
                    Err(DecodingError::IoError(e))
                        if more && e.kind() == ErrorKind::UnexpectedEof =>
                    {
                        return Ok(None);
                    }
                    Err(e) => {
                        return Err(e).wrap_err_with(|| format!("Invalid indexed PNG {digest}"));
                    }
                }
            }
            _ => 8,
        };
        if pixels.saturating_mul(per_pixel) > allowance as u64 - len {
            return Ok(None);
        }
        let mut bytes = Vec::with_capacity(len as usize);
        reader.take(len).read_to_end(&mut bytes)?;
        let bytes = Self::verified(digest, bytes)?;
        self.decode_original(digest, side, repair, bytes).map(Some)
    }

    fn read_original(
        &self,
        digest: &CanvasAssetDigest,
        side: u32,
        repair: bool,
    ) -> Result<CanvasImageLevel> {
        self.decode_original(digest, side, repair, self.read(digest)?)
    }

    fn decode_original(
        &self,
        digest: &CanvasAssetDigest,
        side: u32,
        repair: bool,
        bytes: Vec<u8>,
    ) -> Result<CanvasImageLevel> {
        let (image, _) = CanvasRaster::decode(&bytes)?;
        drop(bytes);
        let original = Some(image.size());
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
            if repair {
                self.cache_levels(digest, &CanvasPyramid::new(&image), true);
            } else {
                self.prepare_preview(digest, &image);
            }
            image.downsample(side)
        };
        Ok(CanvasImageLevel {
            side,
            pixels,
            original,
            decoded_source: true,
        })
    }
}

#[cfg(test)]
#[path = "canvas_assets_tests.rs"]
mod tests;

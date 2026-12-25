use super::CanvasAssetDigest;
use super::CanvasImageLevel;
use super::CanvasRaster;
use super::canvas_pyramid::CanvasPyramid;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::fs;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use tempfile::NamedTempFile;

/// Immutable, content-addressed original images shared by local revisions.
/// No imported file ID, URL or document path is used as a filename.
#[derive(Clone, Debug)]
pub struct CanvasAssets {
    pub directory: PathBuf,
}

impl CanvasAssets {
    pub(super) fn path(&self, digest: &CanvasAssetDigest) -> PathBuf {
        self.directory.join(digest.to_string())
    }

    pub fn read(&self, digest: &CanvasAssetDigest) -> Result<Vec<u8>> {
        let bytes = fs::read(self.path(digest))
            .wrap_err_with(|| format!("Missing original image {digest}"))?;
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
        let mut file = NamedTempFile::new_in(&self.directory)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(path) {
            Ok(_) => {}
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
                self.read(&digest)?;
            }
            Err(error) => return Err(error.error.into()),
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
    fn cached_level(
        &self,
        digest: &CanvasAssetDigest,
        side: u32,
    ) -> Result<Option<CanvasImageLevel>> {
        match CanvasPyramid::read(&self.preview_path(digest), side) {
            Ok(level) => Ok(level),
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

    fn read_original(
        &self,
        digest: &CanvasAssetDigest,
        side: u32,
        repair: bool,
    ) -> Result<CanvasImageLevel> {
        let (image, _) = CanvasRaster::decode(&self.read(digest)?)?;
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

/// Use a flushed sibling temporary for atomic writes. User-supplied destinations
/// always use create-only publication. Only CT-owned mutable state can replace.
pub(super) fn publish(
    path: &Path,
    replace: bool,
    write: impl FnOnce(&mut NamedTempFile) -> Result<()>,
) -> Result<()> {
    publish_atomic(path, replace, |file| {
        write(file)?;
        file.as_file().sync_all()?;
        Ok(())
    })
}

/// Disposable previews need atomic visibility. Revisions, user exports
/// and originals use durable publication in addition to this rename.
pub(super) fn publish_atomic(
    path: &Path,
    replace: bool,
    write: impl FnOnce(&mut NamedTempFile) -> Result<()>,
) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(parent)
        .wrap_err_with(|| format!("Opening destination directory {}", parent.display()))?;
    write(&mut file)?;
    let result = if replace {
        file.persist(path)
    } else {
        file.persist_noclobber(path)
    };
    result
        .map_err(|e| e.error)
        .wrap_err_with(|| format!("Publishing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
#[path = "canvas_assets_tests.rs"]
mod tests;

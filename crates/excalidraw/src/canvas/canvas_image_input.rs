use super::CanvasAssets;
use super::CanvasImage;
use super::CanvasImageMime;
use super::CanvasRaster;
use eyre::Context;
use eyre::Result;
use std::fs;
use std::path::Path;

/// One decoded source before it joins the document. A dropped file keeps
/// its exact original bytes. Only clipboard RGBA needs a PNG encoder.
pub struct CanvasImageInput {
    pixels: CanvasRaster,
    original: Option<(Vec<u8>, CanvasImageMime)>,
}

impl From<CanvasRaster> for CanvasImageInput {
    fn from(pixels: CanvasRaster) -> Self {
        Self {
            pixels,
            original: None,
        }
    }
}

impl CanvasImageInput {
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = fs::read(path).wrap_err_with(|| format!("Reading image {}", path.display()))?;
        let (pixels, mime) = CanvasRaster::decode(&bytes)
            .wrap_err_with(|| format!("Opening image {}", path.display()))?;
        Ok(Self {
            pixels,
            original: Some((bytes, mime)),
        })
    }

    pub fn size(&self) -> [u32; 2] {
        self.pixels.size()
    }

    pub fn save(self, assets: &CanvasAssets) -> Result<CanvasImage> {
        match self.original {
            Some((bytes, mime)) => CanvasImage::save(assets, &self.pixels, &bytes, mime),
            None => CanvasImage::paste(assets, &self.pixels),
        }
    }

    /// Display an inexpensive preview before encoding or writing levels.
    /// Both durable images and all mip levels use the original pixels.
    pub fn save_with_preview(
        self,
        assets: &CanvasAssets,
        preview: impl FnOnce(&CanvasRaster),
    ) -> Result<CanvasImage> {
        preview(&self.pixels.paste_preview());
        self.save(assets)
    }
}

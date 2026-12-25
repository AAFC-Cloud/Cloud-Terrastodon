use super::CanvasAssets;
use super::CanvasDocument;
use super::CanvasRaster;
use super::CanvasRect;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::CanvasViewport;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use std::fs;
use std::path::Path;

/// A verified, stored source ready to be placed on the canvas. It is safe to
/// pass this small result back to an editor while the user pans or zooms.
#[derive(Clone, Debug)]
pub struct CanvasImage {
    digest: String,
    mime: &'static str,
    size: [u32; 2],
}

impl CanvasImage {
    fn save(
        assets: &CanvasAssets,
        pixels: &CanvasRaster,
        bytes: &[u8],
        mime: &'static str,
    ) -> Result<Self> {
        let digest = assets.store(bytes)?;
        assets.prepare_preview(&digest, pixels)?;
        Ok(Self {
            digest,
            mime,
            size: pixels.size(),
        })
    }

    /// Retain original PNG/JPEG bytes and their metadata, even on lossy JPEG.
    pub fn read(assets: &CanvasAssets, path: &Path) -> Result<Self> {
        let bytes = fs::read(path).wrap_err_with(|| format!("Reading image {}", path.display()))?;
        let (pixels, mime) = CanvasRaster::decode(&bytes)?;
        Self::save(assets, &pixels, &bytes, mime)
    }

    /// Clipboard RGBA is encoded once. Reduced levels come from those pixels.
    pub fn paste(assets: &CanvasAssets, pixels: &CanvasRaster) -> Result<Self> {
        Self::paste_with_preview(assets, pixels, |_| {})
    }

    /// Supply an early, bounded preview on the worker before PNG encoding.
    /// The generated level also becomes the first mip on disk.
    pub fn paste_with_preview(
        assets: &CanvasAssets,
        pixels: &CanvasRaster,
        preview: impl FnOnce(&CanvasRaster),
    ) -> Result<Self> {
        let reduced = pixels.shrink(CanvasRaster::PREVIEW_SIDE);
        preview(&reduced);
        let digest = assets.store(&pixels.png()?)?;
        assets.prepare_preview(&digest, &reduced)?;
        Ok(Self {
            digest,
            mime: "image/png",
            size: pixels.size(),
        })
    }

    pub(super) fn vector(assets: &CanvasAssets, svg: &str) -> Result<Self> {
        let size = CanvasRaster::svg(svg.as_bytes(), 256)?.size();
        Ok(Self {
            digest: assets.store(svg.as_bytes())?,
            mime: "image/svg+xml",
            size,
        })
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn place(
        &self,
        doc: &CanvasDocument,
        center: [f64; 2],
        width: Option<f64>,
    ) -> Result<CanvasDocument> {
        let width = width.or_else(|| (self.mime == "image/svg+xml").then_some(80.));
        let bounds = Self::placement(self.size, doc.viewport, center, width)?;
        doc.place_image(self.digest.clone(), self.mime, bounds)
    }

    /// Both the live preview and the final insertion use the view at paste time.
    pub fn placement(
        size: [u32; 2],
        view: CanvasViewport,
        center: [f64; 2],
        width: Option<f64>,
    ) -> Result<CanvasRect> {
        ensure!(!size.contains(&0), "Invalid source image size");
        view.validate()?;
        let [w, h] = size.map(f64::from);
        let width = width
            .unwrap_or_else(|| w.min(0.7 * view.size[0].min(view.size[1] * w / h) / view.zoom));
        ensure!(
            width.is_finite() && width > 0.,
            "Choose a positive image width"
        );
        let height = width * h / w;
        let bounds = CanvasRect {
            x: center[0] - width / 2.,
            y: center[1] - height / 2.,
            width,
            height,
        };
        bounds.validate()?;
        Ok(bounds)
    }

    pub fn insert(
        &self,
        store: &CanvasStore,
        base: &CanvasSnapshot,
        x: Option<f64>,
        y: Option<f64>,
        width: Option<f64>,
    ) -> Result<CanvasSnapshot> {
        let [cx, cy] = base.document.viewport.center;
        let next = self.place(&base.document, [x.unwrap_or(cx), y.unwrap_or(cy)], width)?;
        store.commit(
            base,
            next,
            if self.mime == "image/svg+xml" {
                "Insert icon"
            } else {
                "Insert image"
            },
        )
    }
}

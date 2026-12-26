use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasCoordinate;
use super::CanvasDocument;
use super::CanvasImageInput;
use super::CanvasImageMime;
use super::CanvasImageWidth;
use super::CanvasRaster;
use super::CanvasRect;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::CanvasViewport;
use super::canvas_document::validate_box;
use eyre::Result;
use eyre::ensure;
use std::path::Path;

/// A verified, stored source ready to be placed on the canvas. It is safe to
/// pass this small result back to an editor while the user pans or zooms.
#[derive(Clone, Debug)]
pub struct CanvasImage {
    digest: CanvasAssetDigest,
    mime: CanvasImageMime,
    size: [u32; 2],
}

impl CanvasImage {
    pub(super) fn save(
        assets: &CanvasAssets,
        pixels: &CanvasRaster,
        bytes: &[u8],
        mime: CanvasImageMime,
    ) -> Result<Self> {
        let digest = assets.store(bytes)?;
        assets.prepare_preview(&digest, pixels);
        Ok(Self {
            digest,
            mime,
            size: pixels.size(),
        })
    }

    /// Retain the exact source bytes, including color metadata and animation frames.
    pub fn read(assets: &CanvasAssets, path: &Path) -> Result<Self> {
        CanvasImageInput::read(path)?.save(assets)
    }

    /// Clipboard RGBA is encoded once. Reduced levels come from those pixels.
    pub fn paste(assets: &CanvasAssets, pixels: &CanvasRaster) -> Result<Self> {
        Self::save(assets, pixels, &pixels.png()?, CanvasImageMime::Png)
    }

    pub(super) fn vector_size(svg: &str) -> Result<[u32; 2]> {
        let tree = CanvasRaster::tree(svg.as_bytes())?;
        Ok(CanvasRaster::svg_dimensions(&tree, 256).0)
    }

    pub(super) fn vector(assets: &CanvasAssets, svg: &str) -> Result<Self> {
        let size = Self::vector_size(svg)?;
        Ok(Self {
            digest: assets.store(svg.as_bytes())?,
            mime: CanvasImageMime::Svg,
            size,
        })
    }

    pub fn digest(&self) -> &CanvasAssetDigest {
        &self.digest
    }

    pub(super) fn mime(&self) -> CanvasImageMime {
        self.mime
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn place(
        &self,
        doc: &CanvasDocument,
        center: [f64; 2],
        width: Option<CanvasImageWidth>,
    ) -> Result<CanvasDocument> {
        let bounds = self.bounds(doc.viewport, center, width)?;
        doc.place_image(self.digest, self.mime, Some(self.size), bounds)
    }

    fn bounds(
        &self,
        view: CanvasViewport,
        center: [f64; 2],
        width: Option<CanvasImageWidth>,
    ) -> Result<CanvasRect> {
        let width =
            width.or_else(|| (self.mime == CanvasImageMime::Svg).then_some(CanvasImageWidth::ICON));
        Self::placement(self.size, view, center, width)
    }

    /// Both the live preview and the final insertion use the view at paste time.
    pub fn placement(
        size: [u32; 2],
        view: CanvasViewport,
        center: [f64; 2],
        width: Option<CanvasImageWidth>,
    ) -> Result<CanvasRect> {
        ensure!(!size.contains(&0), "Invalid source image size");
        view.validate()?;
        let [w, h] = size.map(f64::from);
        let width = width
            .map(CanvasImageWidth::get)
            .unwrap_or_else(|| w.min(0.7 * view.size[0].min(view.size[1] * w / h) / view.zoom));
        let height = width * h / w;
        let bounds = CanvasRect {
            x: center[0] - width / 2.,
            y: center[1] - height / 2.,
            width,
            height,
        };
        validate_box(bounds)?;
        Ok(bounds)
    }

    pub fn insert(
        &self,
        store: &CanvasStore,
        base: &CanvasSnapshot,
        x: Option<CanvasCoordinate>,
        y: Option<CanvasCoordinate>,
        width: Option<CanvasImageWidth>,
    ) -> Result<CanvasSnapshot> {
        let view = base.document.viewport;
        let bounds = self.bounds(view, view.insertion_point(x, y)?, width)?;
        self.insert_at(store, base, bounds)
    }

    /// Preserve the exact rectangle used by the preview, even after a pan.
    pub fn insert_at(
        &self,
        store: &CanvasStore,
        base: &CanvasSnapshot,
        bounds: CanvasRect,
    ) -> Result<CanvasSnapshot> {
        let next = base
            .document
            .place_image(self.digest, self.mime, Some(self.size), bounds)?;
        store.commit(
            base,
            next,
            if self.mime == CanvasImageMime::Svg {
                "Insert icon"
            } else {
                "Insert image"
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_rejects_empty_or_overflowed_geometry_and_resolves_partial_centers() -> Result<()> {
        let view = CanvasViewport {
            center: [-73., 451.],
            ..Default::default()
        };
        assert_eq!(
            view.insertion_point(Some(8.0.try_into()?), None)?,
            [8., 451.]
        );
        assert_eq!(
            view.insertion_point(None, Some(0.0.try_into()?))?,
            [-73., 0.]
        );
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(CanvasCoordinate::try_from(invalid).is_err());
            let bad = CanvasViewport {
                center: [invalid, 0.],
                ..view
            };
            assert!(bad.insertion_point(None, None).is_err());
        }
        for width in [0., -1., f64::NAN, f64::INFINITY] {
            assert!(CanvasImageWidth::try_from(width).is_err());
        }
        // Finite, positive widths can still overflow or underflow the height.
        assert!(
            CanvasImage::placement(
                [8, 2],
                view,
                view.center,
                Some(f64::from_bits(1).try_into()?)
            )
            .is_err()
        );
        assert!(
            CanvasImage::placement([2, 8], view, view.center, Some(f64::MAX.try_into()?)).is_err()
        );
        let bounds = CanvasImage::placement([6, 4], view, view.center, Some(120.0.try_into()?))?;
        assert_eq!(bounds.center(), view.center);
        assert_eq!([bounds.width, bounds.height], [120., 80.]);
        Ok(())
    }
}

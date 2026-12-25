use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasImageMime;
use super::CanvasRaster;
use eyre::Result;
use facet::Facet;

/// Inspect the actual original with the same decoders as the renderer.
/// The CLI check never reads or creates a reduced preview.
#[derive(Clone, Debug, Facet, PartialEq)]
#[repr(u8)]
#[facet(tag = "kind", rename_all = "snake_case")]
pub enum CanvasImageStatus {
    Raster {
        mime: CanvasImageMime,
        size: [u32; 2],
    },
    Vector {
        size: [f32; 2],
    },
    Unavailable {
        reason: String,
    },
}

impl CanvasImageStatus {
    pub const NO_SOURCE: &str =
        "No supported embedded image data. CT does not load external image addresses.";

    pub(super) fn read(
        assets: &CanvasAssets,
        digest: &CanvasAssetDigest,
        is_svg: bool,
    ) -> Result<Self> {
        let bytes = assets.read(digest)?;
        if is_svg {
            let size = CanvasRaster::tree(&bytes)?.size();
            return Ok(Self::Vector {
                size: [size.width(), size.height()],
            });
        }
        let (pixels, mime) = CanvasRaster::decode(&bytes)?;
        Ok(Self::Raster {
            mime,
            size: pixels.size(),
        })
    }
}

cloud_terrastodon_registry::register_thing!(CanvasImageStatus);

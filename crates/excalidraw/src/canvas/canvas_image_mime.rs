use facet::Facet;
use image::ImageFormat;
use std::fmt;
use std::path::Path;

/// Image encodings CT can render. An imported scene can carry other media
/// types in its original metadata, which the editable export preserves.
/// See the Excalidraw [files map](https://docs.excalidraw.com/docs/codebase/json-schema).
#[derive(Clone, Copy, Debug, Facet, PartialEq, Eq)]
#[repr(u8)]
pub enum CanvasImageMime {
    #[facet(rename = "image/png")]
    Png,
    #[facet(rename = "image/jpeg")]
    Jpeg,
    #[facet(rename = "image/svg+xml")]
    Svg,
    #[facet(rename = "image/gif")]
    Gif,
    #[facet(rename = "image/webp")]
    Webp,
    #[facet(rename = "image/bmp")]
    Bmp,
    #[facet(rename = "image/x-icon")]
    Ico,
}

impl CanvasImageMime {
    pub const RASTERS: &str = "PNG, JPEG, GIF, WebP, BMP or ICO";

    pub(super) fn supported(mime: &str) -> Option<Self> {
        match mime.to_ascii_lowercase().as_str() {
            "image/svg+xml" => Some(Self::Svg),
            "image/jfif" | "image/jpg" => Some(Self::Jpeg),
            mime => ImageFormat::from_mime_type(mime).and_then(Self::raster),
        }
    }

    /// Only a hint for file drops. The decoder checks the actual bytes.
    pub fn raster_path(path: &Path) -> bool {
        path.extension()
            .and_then(ImageFormat::from_extension)
            .and_then(Self::raster)
            .is_some()
    }

    pub(super) fn raster(format: ImageFormat) -> Option<Self> {
        Some(match format {
            ImageFormat::Png => Self::Png,
            ImageFormat::Jpeg => Self::Jpeg,
            ImageFormat::Gif => Self::Gif,
            ImageFormat::WebP => Self::Webp,
            ImageFormat::Bmp => Self::Bmp,
            ImageFormat::Ico => Self::Ico,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Svg => "image/svg+xml",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Bmp => "image/bmp",
            Self::Ico => "image/x-icon",
        }
    }

    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Svg => "svg",
            Self::Gif => "gif",
            Self::Webp => "webp",
            Self::Bmp => "bmp",
            Self::Ico => "ico",
        }
    }
}

impl fmt::Display for CanvasImageMime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

cloud_terrastodon_registry::register_thing!(CanvasImageMime);

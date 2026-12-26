use facet::Facet;
use std::path::Path;

/// Supported on-disk representations. PNG and SVG are also editable only
/// when they carry validated Excalidraw metadata.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
pub enum CanvasFormat {
    Excalidraw,
    JsonCanvas,
    Png,
    Svg,
}

impl CanvasFormat {
    pub const ALL: [Self; 4] = [Self::Excalidraw, Self::JsonCanvas, Self::Png, Self::Svg];

    pub fn label(self) -> &'static str {
        match self {
            Self::Excalidraw => "Excalidraw",
            Self::JsonCanvas => "JSON Canvas",
            Self::Png => "PNG",
            Self::Svg => "SVG",
        }
    }

    /// Canonical extensions used in managed editor addresses and exports.
    pub fn from_extension(extension: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|format| format.extension() == extension)
    }

    pub fn for_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        if extension == "json" {
            Some(Self::Excalidraw)
        } else {
            Self::from_extension(&extension)
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Excalidraw => "excalidraw",
            Self::JsonCanvas => "canvas",
            Self::Png => "png",
            Self::Svg => "svg",
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasFormat);

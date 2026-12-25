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
    pub fn for_path(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "excalidraw" | "json" => Some(Self::Excalidraw),
            "canvas" => Some(Self::JsonCanvas),
            "png" => Some(Self::Png),
            "svg" => Some(Self::Svg),
            _ => None,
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

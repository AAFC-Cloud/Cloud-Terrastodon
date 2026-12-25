use facet::Facet;
use std::fmt;

/// Image encodings CT can create. An imported scene can carry other media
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
}

impl CanvasImageMime {
    pub(super) fn supported(mime: &str) -> Option<Self> {
        [Self::Png, Self::Jpeg, Self::Svg]
            .into_iter()
            .find(|item| item.as_str().eq_ignore_ascii_case(mime))
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Svg => "image/svg+xml",
        }
    }

    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Svg => "svg",
        }
    }
}

impl fmt::Display for CanvasImageMime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

cloud_terrastodon_registry::register_thing!(CanvasImageMime);

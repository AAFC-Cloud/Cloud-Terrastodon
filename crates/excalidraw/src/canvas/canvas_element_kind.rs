use facet::Facet;

/// Geometry recognized by the native editor. Other scene records survive
/// editing and export unchanged, including their original type names.
#[derive(Clone, Copy, Debug, Facet, PartialEq, Eq)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum CanvasElementKind {
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Freedraw,
    Text,
    Image,
    Unknown,
}

impl CanvasElementKind {
    pub fn is_path(self) -> bool {
        matches!(self, Self::Line | Self::Arrow | Self::Freedraw)
    }

    pub fn is_shape(self) -> bool {
        matches!(self, Self::Rectangle | Self::Ellipse | Self::Diamond)
    }

    pub(super) fn from_wire(name: &str) -> Self {
        match name {
            "rectangle" => Self::Rectangle,
            "ellipse" => Self::Ellipse,
            "diamond" => Self::Diamond,
            "arrow" => Self::Arrow,
            "line" => Self::Line,
            "freedraw" => Self::Freedraw,
            "text" => Self::Text,
            "image" => Self::Image,
            _ => Self::Unknown,
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasElementKind);

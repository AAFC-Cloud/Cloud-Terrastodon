use super::JsonCanvasNodeKind;
use facet::Facet;

/// A rendering choice, separate from the standard JSON Canvas node types.
#[derive(Clone, Copy, Debug, Facet, Eq, PartialEq)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum CanvasCardKind {
    Text,
    Group,
    File,
    Link,
    Resource,
}

impl From<JsonCanvasNodeKind> for CanvasCardKind {
    fn from(kind: JsonCanvasNodeKind) -> Self {
        match kind {
            JsonCanvasNodeKind::Text => Self::Text,
            JsonCanvasNodeKind::Group => Self::Group,
            JsonCanvasNodeKind::File => Self::File,
            JsonCanvasNodeKind::Link => Self::Link,
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasCardKind);

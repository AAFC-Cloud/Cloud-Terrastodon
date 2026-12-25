use facet::Facet;

/// Node vocabulary in [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/#nodes).
#[derive(Clone, Copy, Debug, Facet, Eq, PartialEq)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum JsonCanvasNodeKind {
    Text,
    Group,
    File,
    Link,
}

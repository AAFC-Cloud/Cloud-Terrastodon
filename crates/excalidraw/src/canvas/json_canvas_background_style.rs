use facet::Facet;

/// How to fit a group background in [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/#group).
/// Keep future vocabulary intact without loading the referenced file.
#[derive(Clone, Debug, Facet, Eq, PartialEq)]
#[repr(C)]
#[facet(rename_all = "lowercase")]
pub enum JsonCanvasBackgroundStyle {
    Cover,
    Ratio,
    Repeat,
    #[facet(other)]
    Other(String),
}

cloud_terrastodon_registry::register_thing!(JsonCanvasBackgroundStyle);

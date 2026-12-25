use facet::Facet;

/// Endpoint decoration in [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/#edges).
#[derive(Clone, Copy, Debug, Facet, Eq, PartialEq)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum JsonCanvasEnd {
    None,
    Arrow,
}

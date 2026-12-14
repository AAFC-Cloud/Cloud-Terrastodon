use facet::Facet;

/// Unavailable leaves are discoverable during migration. They cannot prove
/// a pipeline type or be invoked as if they returned unit.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum Output {
    Unavailable,
    Unit,
    Value(String),
    Stream(String),
}

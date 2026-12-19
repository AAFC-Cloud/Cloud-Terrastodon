use facet::Facet;

/// Logical size of an admitted stream after producer completion. Only the
/// stream reader may construct this value, independently of retained history.
#[derive(Facet)]
pub(crate) struct StreamCardinality(pub(super) usize);

impl StreamCardinality {
    pub(crate) fn rows(&self) -> usize {
        self.0
    }
}

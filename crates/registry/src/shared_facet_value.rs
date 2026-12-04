use facet::Facet;
use facet_reflect::Peek;

/// An owned Facet value whose concrete type can be shared across threads.
pub trait SharedFacetValue: Send + Sync {
    fn peek(&self) -> Peek<'_, 'static>;
}

impl<T: Facet<'static> + Send + Sync> SharedFacetValue for T {
    fn peek(&self) -> Peek<'_, 'static> {
        Peek::new(self)
    }
}

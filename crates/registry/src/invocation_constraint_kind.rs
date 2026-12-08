use facet::Facet;
use facet::Shape;

/// Names a typed argument that can constrain an approved invocation.
pub struct InvocationConstraintKind {
    pub shape: &'static Shape,
    pub name: &'static str,
}

impl InvocationConstraintKind {
    pub const fn of<T: Facet<'static>>(name: &'static str) -> Self {
        Self {
            shape: T::SHAPE,
            name,
        }
    }
}

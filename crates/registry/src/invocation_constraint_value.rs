use crate::InvocationConstraintKind;
use facet::Facet;
use std::fmt::Display;

/// A domain value that can bind the concrete arguments of an invocation.
pub trait InvocationConstraintValue: Facet<'static> + Display + Eq + Send + Sync + 'static {
    const KIND: InvocationConstraintKind;
}

/// Supply a label and typed comparison for explicit plan bindings.
#[macro_export]
macro_rules! register_invocation_constraint {
    ($ty:ty, $name:literal) => {
        impl $crate::InvocationConstraintValue for $ty {
            const KIND: $crate::InvocationConstraintKind =
                $crate::InvocationConstraintKind::of::<Self>($name);
        }
    };
}

use crate::InvocationConstraintKind;
use crate::InvocationConstraintValue;
use std::any::Any;
use std::fmt;
use std::sync::Arc;

/// A typed binding retained from preparation through request admission.
#[derive(Clone)]
pub(crate) struct InvocationConstraint {
    pub kind: &'static InvocationConstraintKind,
    value: Arc<dyn Any + Send + Sync>,
    equal: fn(&dyn Any, &dyn Any) -> bool,
    display: fn(&dyn Any, &mut fmt::Formatter<'_>) -> fmt::Result,
}

impl InvocationConstraint {
    pub fn new<T: InvocationConstraintValue>(value: T) -> Self {
        Self {
            kind: &T::KIND,
            value: Arc::new(value),
            equal: |left, right| left.downcast_ref::<T>() == right.downcast_ref::<T>(),
            display: |value, formatter| value.downcast_ref::<T>().ok_or(fmt::Error)?.fmt(formatter),
        }
    }

    pub fn same_kind(&self, other: &Self) -> bool {
        self.value.as_ref().type_id() == other.value.as_ref().type_id()
    }
}

impl PartialEq for InvocationConstraint {
    fn eq(&self, other: &Self) -> bool {
        self.same_kind(other) && (self.equal)(self.value.as_ref(), other.value.as_ref())
    }
}

impl Eq for InvocationConstraint {}

impl fmt::Display for InvocationConstraint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: ", self.kind.name)?;
        (self.display)(self.value.as_ref(), formatter)
    }
}

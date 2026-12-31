use facet_reflect::Peek;
use facet_reflect::PeekDynamicValue;
use facet_reflect::PeekListLike;

/// Backing row collection for [`crate::reflected_output_table::ReflectedOutputTable`],
/// supporting both statically typed Facet lists and dynamic JSON arrays.
pub(crate) enum ReflectedOutputRows<'a> {
    Record(Peek<'a, 'static>),
    List(PeekListLike<'a, 'static>),
    DynamicArray(PeekDynamicValue<'a, 'static>),
}

impl<'a> ReflectedOutputRows<'a> {
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Record(_) => 1,
            Self::List(rows) => rows.len(),
            Self::DynamicArray(array) => array.array_len().unwrap_or(0),
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub(crate) fn get(&self, index: usize) -> Option<Peek<'a, 'static>> {
        match self {
            Self::Record(value) => (index == 0).then_some(*value),
            Self::List(rows) => rows.get(index),
            Self::DynamicArray(array) => array.array_get(index),
        }
    }
}

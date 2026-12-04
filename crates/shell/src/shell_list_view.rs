use eyre::Result;
use eyre::eyre;
use facet_reflect::Peek;
use facet_reflect::PeekListLike;
use facet_value::VArray;
use facet_value::Value;

/// Borrow the items of a typed collection or an array produced by a shell expression.
#[derive(Clone, Copy)]
pub(crate) enum ShellListView<'value> {
    Reflected(PeekListLike<'value, 'static>),
    Dynamic(&'value VArray),
}

impl<'value> ShellListView<'value> {
    pub(crate) fn new(value: Peek<'value, 'static>) -> Option<Self> {
        let value = value.innermost_peek();
        if let Ok(dynamic) = value.get::<Value>() {
            return dynamic.as_array().map(Self::Dynamic);
        }
        value.into_list_like().ok().map(Self::Reflected)
    }

    pub(crate) fn len(self) -> usize {
        match self {
            Self::Reflected(rows) => rows.len(),
            Self::Dynamic(rows) => rows.len(),
        }
    }

    pub(crate) fn get(self, index: usize) -> Option<Peek<'value, 'static>> {
        match self {
            Self::Reflected(rows) => rows.get(index),
            Self::Dynamic(rows) => rows.get(index).map(Peek::new),
        }
    }

    pub(crate) fn iter(self) -> impl Iterator<Item = Result<Peek<'value, 'static>>> {
        (0..self.len()).map(move |index| {
            self.get(index)
                .ok_or_else(|| eyre!("could not inspect list item {index}"))
        })
    }
}

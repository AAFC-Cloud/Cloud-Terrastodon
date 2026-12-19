use std::sync::Arc;

/// A refresh may reuse a prior revision for display, but never as an exact snapshot.
pub(crate) enum LoadState<T> {
    Loading,
    Refreshing(Arc<T>),
    Ready(Arc<T>),
}

impl<T> LoadState<T> {
    pub fn visible(self) -> Option<Arc<T>> {
        match self {
            Self::Loading => None,
            Self::Refreshing(value) | Self::Ready(value) => Some(value),
        }
    }
}

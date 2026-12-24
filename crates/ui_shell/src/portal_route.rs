//! Host-defined route trait stored inside tab visit histories.

/// A navigation destination managed by [`crate::portal_tabs::PortalTabs`].
pub trait PortalRoute: Clone + PartialEq + Eq + 'static {
    /// Default landing route for a fresh or cleared tab.
    #[must_use]
    fn home() -> Self;

    /// Fallback route when a resource referenced by a history visit is deleted.
    #[must_use]
    fn fallback_after_delete(&self) -> Self {
        Self::home()
    }
}

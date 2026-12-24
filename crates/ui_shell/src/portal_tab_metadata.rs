//! Per-tab host metadata lifecycle hook.

use crate::portal_tab_id::PortalTabId;

/// Host-owned metadata stored beside each [`crate::portal_tab::PortalTab`] and
/// reset whenever the tab opens, navigates, duplicates, or reopens.
pub trait PortalTabMetadata<R>: Clone + Default + 'static {
    /// Reset metadata for `id` displaying `route`.
    fn reset_for(&mut self, id: PortalTabId, route: &R);
}

impl<R> PortalTabMetadata<R> for () {
    fn reset_for(&mut self, _id: PortalTabId, _route: &R) {}
}

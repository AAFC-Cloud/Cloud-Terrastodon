use crate::portal_page::PortalPage;

/// An explicit navigation request from a live solicit panel.
pub(crate) enum NotebookInputAction {
    Browse(PortalPage),
    Favorites,
}

use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_shell::FavoriteId;
use cloud_terrastodon_shell::NavigationAddress;

/// Portable favorites have no native tab until their account and project
/// are resolved. Defer the same resolver used for a click until release.
pub(crate) enum PortalDragDestination {
    Tab(PortalTabOpen),
    Favorite {
        id: FavoriteId,
        epoch: u64,
        address: NavigationAddress,
    },
}

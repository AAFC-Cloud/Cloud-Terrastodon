use crate::FavoriteFolderId;
use crate::FavoriteFormat;
use crate::FavoriteItemId;
use facet::Facet;

/// Read-only row for manager searches, previews and terminal listing.
#[derive(Clone, Debug, Facet)]
pub struct FavoriteRow {
    pub id: FavoriteItemId,
    pub parent: Option<FavoriteFolderId>,
    pub path: String,
    pub name: String,
    pub format: Option<FavoriteFormat>,
    pub address: Option<String>,
    pub scope: Option<String>,
    pub revision: u64,
}
cloud_terrastodon_registry::register_thing!(FavoriteRow);

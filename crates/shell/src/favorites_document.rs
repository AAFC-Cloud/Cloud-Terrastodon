use crate::Favorite;
use crate::FavoriteFolder;
use crate::FavoriteFolderId;
use crate::FavoriteId;
use facet::Facet;
use std::collections::BTreeMap;

/// Versioned wire format for local storage and native import/export.
/// Only a validated FavoritesLibrary can publish this document.
#[derive(Clone, Debug, Facet, PartialEq, Eq)]
#[facet(deny_unknown_fields)]
pub(crate) struct FavoritesDocument {
    pub version: u32,
    pub revision: u64,
    pub folders: BTreeMap<FavoriteFolderId, FavoriteFolder>,
    pub favorites: BTreeMap<FavoriteId, Favorite>,
}

impl FavoritesDocument {
    pub const VERSION: u32 = 1;
}

impl Default for FavoritesDocument {
    fn default() -> Self {
        Self {
            version: Self::VERSION,
            revision: 0,
            folders: FavoriteFolderId::ROOTS
                .into_iter()
                .filter_map(|root| {
                    Some((
                        root,
                        FavoriteFolder {
                            name: root.root_name()?.to_owned(),
                            children: Vec::new(),
                        },
                    ))
                })
                .collect(),
            favorites: BTreeMap::new(),
        }
    }
}

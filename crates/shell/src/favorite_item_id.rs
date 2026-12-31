use crate::FavoriteFolderId;
use crate::FavoriteId;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// The stable identity of a child in a mixed, ordered folder.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Facet)]
#[facet(proxy=String)]
#[repr(u8)]
pub enum FavoriteItemId {
    Folder(FavoriteFolderId),
    Favorite(FavoriteId),
}

impl FavoriteItemId {
    pub fn folder(self) -> Option<FavoriteFolderId> {
        if let Self::Folder(id) = self {
            Some(id)
        } else {
            None
        }
    }
    pub fn favorite(self) -> Option<FavoriteId> {
        if let Self::Favorite(id) = self {
            Some(id)
        } else {
            None
        }
    }
    pub fn is_root(self) -> bool {
        self.folder()
            .and_then(FavoriteFolderId::root_name)
            .is_some()
    }
}

impl From<FavoriteId> for FavoriteItemId {
    fn from(id: FavoriteId) -> Self {
        Self::Favorite(id)
    }
}
impl From<FavoriteFolderId> for FavoriteItemId {
    fn from(id: FavoriteFolderId) -> Self {
        Self::Folder(id)
    }
}
impl fmt::Display for FavoriteItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Favorite(id) => id.fmt(f),
            Self::Folder(id) => id.fmt(f),
        }
    }
}
impl FromStr for FavoriteItemId {
    type Err = eyre::Report;
    fn from_str(text: &str) -> eyre::Result<Self> {
        if matches!(text, "bar" | "other") || text.starts_with("folder-") {
            Ok(Self::Folder(text.parse()?))
        } else {
            Ok(Self::Favorite(text.parse()?))
        }
    }
}
impl TryFrom<String> for FavoriteItemId {
    type Error = eyre::Report;
    fn try_from(value: String) -> eyre::Result<Self> {
        value.parse()
    }
}
impl From<&FavoriteItemId> for String {
    fn from(value: &FavoriteItemId) -> Self {
        value.to_string()
    }
}
cloud_terrastodon_registry::register_thing!(FavoriteItemId);

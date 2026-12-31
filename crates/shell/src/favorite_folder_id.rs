use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Stable unique identifier for an ordered folder in the favorites library.
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
#[repr(u8)]
pub enum FavoriteFolderId {
    Bar,
    Other,
    Folder(Uuid),
}

impl FavoriteFolderId {
    pub const ROOTS: [Self; 2] = [Self::Bar, Self::Other];
    pub fn root_name(self) -> Option<&'static str> {
        match self {
            Self::Bar => Some("Favorites bar"),
            Self::Other => Some("Other favorites"),
            Self::Folder(_) => None,
        }
    }

    pub fn new() -> Self {
        Self::Folder(Uuid::new_v4())
    }
}

impl Default for FavoriteFolderId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for FavoriteFolderId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bar => formatter.write_str("bar"),
            Self::Other => formatter.write_str("other"),
            Self::Folder(id) => write!(formatter, "folder-{id}"),
        }
    }
}

impl FromStr for FavoriteFolderId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim() {
            "bar" => Ok(Self::Bar),
            "other" => Ok(Self::Other),
            other => Ok(Self::Folder(
                other.strip_prefix("folder-").unwrap_or(other).parse()?,
            )),
        }
    }
}

impl TryFrom<String> for FavoriteFolderId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&FavoriteFolderId> for String {
    fn from(value: &FavoriteFolderId) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(FavoriteFolderId);

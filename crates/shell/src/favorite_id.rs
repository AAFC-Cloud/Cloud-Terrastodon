use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Stable unique identifier for a saved location.
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct FavoriteId(Uuid);

impl FavoriteId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for FavoriteId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for FavoriteId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for FavoriteId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.trim().parse()?))
    }
}

impl TryFrom<String> for FavoriteId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&FavoriteId> for String {
    fn from(value: &FavoriteId) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(FavoriteId);

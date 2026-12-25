use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// The identity of a managed canvas. Imported paths never become storage keys.
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct CanvasId(pub Uuid);

impl CanvasId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for CanvasId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for CanvasId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for CanvasId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.parse()?))
    }
}

impl TryFrom<String> for CanvasId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&CanvasId> for String {
    fn from(value: &CanvasId) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(CanvasId);

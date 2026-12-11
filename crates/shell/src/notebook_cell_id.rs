use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Stable unique identifier for one cell inside a Notebook, preserved across edits and reorders.
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct NotebookCellId(Uuid);

impl NotebookCellId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for NotebookCellId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for NotebookCellId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for NotebookCellId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.trim().parse()?))
    }
}

impl TryFrom<String> for NotebookCellId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&NotebookCellId> for String {
    fn from(value: &NotebookCellId) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellId);

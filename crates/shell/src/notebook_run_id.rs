use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Stable identifier for one Notebook run-all sequence or standalone cell run.
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct NotebookRunId(Uuid);

impl NotebookRunId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for NotebookRunId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for NotebookRunId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for NotebookRunId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.trim().parse()?))
    }
}

impl TryFrom<String> for NotebookRunId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&NotebookRunId> for String {
    fn from(value: &NotebookRunId) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(NotebookRunId);

use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Optional human-readable identifier for addressing a Notebook cell by name.
///
/// Rejects blank strings, whitespace, control characters, and pure nonnegative
/// integers so cell names never collide with 0-based ordinal selectors.
#[derive(Debug, Clone, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct NotebookCellName(String);

impl NotebookCellName {
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let value = raw.into();
        let trimmed = value.trim();
        ensure!(!trimmed.is_empty(), "notebook cell name cannot be blank");
        ensure!(
            trimmed == value,
            "notebook cell name `{value}` cannot have leading or trailing whitespace"
        );
        ensure!(
            !value
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control()),
            "notebook cell name `{value}` cannot contain whitespace or control characters"
        );
        ensure!(
            value.parse::<usize>().is_err(),
            "notebook cell name `{value}` cannot be a plain integer (reserved for ordinal addressing)"
        );
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NotebookCellName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for NotebookCellName {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::new(value)
    }
}

impl TryFrom<String> for NotebookCellName {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        Self::new(value)
    }
}

impl From<&NotebookCellName> for String {
    fn from(value: &NotebookCellName) -> Self {
        value.0.clone()
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellName);

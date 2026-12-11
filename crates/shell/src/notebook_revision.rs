use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Monotonic generational revision number for an event-sourced Notebook.
///
/// Every Notebook mutation or cell execution appends an event that advances
/// `NotebookRevision` by 1, enabling deterministic replay and historical cell
/// addressing via `--revision <N>`.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = u64)]
pub struct NotebookRevision(u64);

impl NotebookRevision {
    pub const INITIAL: Self = Self(0);

    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn as_u64(self) -> u64 {
        self.0
    }

    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

impl fmt::Display for NotebookRevision {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for NotebookRevision {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.trim().parse()?))
    }
}

impl From<u64> for NotebookRevision {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<&NotebookRevision> for u64 {
    fn from(value: &NotebookRevision) -> Self {
        value.0
    }
}

cloud_terrastodon_registry::register_thing!(NotebookRevision);

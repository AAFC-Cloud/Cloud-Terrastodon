use eyre::Report;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Content kind of an atomic Notebook cell.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum NotebookCellKind {
    Markdown,
    #[default]
    Code,
}

impl NotebookCellKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Code => "code",
        }
    }
}

impl fmt::Display for NotebookCellKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for NotebookCellKind {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "markdown" | "md" => Ok(Self::Markdown),
            "code" | "shell" => Ok(Self::Code),
            _ => Err(eyre!(
                "notebook cell kind {value:?} must be `code` or `markdown`"
            )),
        }
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellKind);

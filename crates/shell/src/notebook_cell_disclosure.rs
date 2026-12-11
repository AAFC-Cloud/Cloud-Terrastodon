use facet::Facet;
use std::fmt;

/// Agent output disclosure policy on a Notebook cell.
///
/// Human-authored cells default to [`Self::Private`] so human interactive results
/// are never silently exposed to an Agent until explicitly shared.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum NotebookCellDisclosure {
    #[default]
    Private,
    SharedWithAgent,
}

impl NotebookCellDisclosure {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Private => "Private (human-only)",
            Self::SharedWithAgent => "Shared with agent",
        }
    }

    pub const fn allows_agent_read(self) -> bool {
        matches!(self, Self::SharedWithAgent)
    }

    pub const fn toggled(self) -> Self {
        match self {
            Self::Private => Self::SharedWithAgent,
            Self::SharedWithAgent => Self::Private,
        }
    }
}

impl fmt::Display for NotebookCellDisclosure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Private => "private",
            Self::SharedWithAgent => "shared-with-agent",
        })
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellDisclosure);

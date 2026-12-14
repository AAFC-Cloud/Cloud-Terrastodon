use crate::NotebookRunId;
use crate::NotebookSessionStatus;
use facet::Facet;

/// Typed response from a running window host.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum NotebookHostReply {
    Status(NotebookSessionStatus),
    Started {
        run: NotebookRunId,
        status: NotebookSessionStatus,
    },
    Accepted {
        message: String,
        status: NotebookSessionStatus,
    },
}

impl NotebookHostReply {
    pub fn status(&self) -> &NotebookSessionStatus {
        match self {
            Self::Status(status) | Self::Started { status, .. } | Self::Accepted { status, .. } => {
                status
            }
        }
    }
}

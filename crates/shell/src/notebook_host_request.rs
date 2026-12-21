use crate::NotebookCellId;
use crate::NotebookId;
use crate::NotebookRunId;
use cloud_terrastodon_execution::CallerPrincipal;
use facet::Facet;

/// Typed request sent to a running window host over the existing window RPC.
///
/// The window owns live notebook execution state.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum NotebookHostRequest {
    Start {
        notebook: NotebookId,
    },
    Status {
        notebook: NotebookId,
        run: Option<NotebookRunId>,
    },
    Stop {
        notebook: NotebookId,
    },
    Pause {
        notebook: NotebookId,
    },
    Continue {
        notebook: NotebookId,
        run: Option<NotebookRunId>,
    },
    Cancel {
        notebook: NotebookId,
        run: Option<NotebookRunId>,
    },
    RunAll {
        #[facet(default)]
        caller: Option<CallerPrincipal>,
        notebook: NotebookId,
    },
    CellOutput {
        notebook: NotebookId,
        cell: NotebookCellId,
    },
    CellStart {
        #[facet(default)]
        caller: Option<CallerPrincipal>,
        notebook: NotebookId,
        selector: String,
    },
    CellApprove {
        notebook: NotebookId,
        run: NotebookRunId,
        cell: crate::NotebookCellId,
        source: String,
    },
    CellCancel {
        notebook: NotebookId,
        selector: String,
        run: Option<NotebookRunId>,
    },
}

impl NotebookHostRequest {
    pub fn notebook(&self) -> NotebookId {
        match self {
            Self::Start { notebook }
            | Self::Status { notebook, .. }
            | Self::Stop { notebook }
            | Self::Pause { notebook }
            | Self::Continue { notebook, .. }
            | Self::Cancel { notebook, .. }
            | Self::RunAll { notebook, .. }
            | Self::CellOutput { notebook, .. }
            | Self::CellStart { notebook, .. }
            | Self::CellApprove { notebook, .. }
            | Self::CellCancel { notebook, .. } => *notebook,
        }
    }
}

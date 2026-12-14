use facet::Facet;

/// Lifecycle of one cell inside a Notebook run.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum NotebookCellRunStatus {
    Queued,
    Running,
    Paused,
    WaitingForApproval,
    Background,
    Completed,
    Failed,
    Cancelled,
    Superseded,
}

impl NotebookCellRunStatus {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Running | Self::Paused | Self::WaitingForApproval | Self::Background
        )
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Superseded
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::WaitingForApproval => "waiting for approval",
            Self::Background => "background",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Superseded => "superseded",
        }
    }
}

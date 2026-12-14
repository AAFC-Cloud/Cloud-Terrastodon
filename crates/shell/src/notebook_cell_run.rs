use crate::NotebookCellId;
use crate::NotebookCellRunStatus;
use crate::NotebookRevision;
use facet::Facet;
use jiff::Timestamp;

/// One cell scheduled inside a [`crate::NotebookRun`].
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookCellRun {
    pub cell_id: NotebookCellId,
    /// Source captured when the run was scheduled. Editing the saved cell does
    /// not silently replace this work.
    pub source: String,
    /// Saved Notebook revision the source came from.
    pub saved_revision: NotebookRevision,
    pub status: NotebookCellRunStatus,
    /// Live UI execution revision assigned when the cell is launched.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub run_revision: Option<u64>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub started_at: Option<Timestamp>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub finished_at: Option<Timestamp>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub message: Option<String>,
}

impl NotebookCellRun {
    pub fn queued(
        cell_id: NotebookCellId,
        source: String,
        saved_revision: NotebookRevision,
    ) -> Self {
        Self {
            cell_id,
            source,
            saved_revision,
            status: NotebookCellRunStatus::Queued,
            run_revision: None,
            started_at: None,
            finished_at: None,
            message: None,
        }
    }

    pub fn finish(&mut self, status: NotebookCellRunStatus, message: Option<String>) {
        self.status = status;
        self.finished_at = Some(Timestamp::now());
        self.message = message;
    }
}

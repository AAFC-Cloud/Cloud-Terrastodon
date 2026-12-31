use super::NotebookCellRun;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use std::time::Instant;
use teamy_cancellation::CancellationToken;
use tokio::sync::oneshot;

/// A live notebook job owns both its timer and its cancellation handle.
/// Removing the completion receiver ends the running state in one transition.
pub(super) struct NotebookCellExecution {
    pub origin: ExecutionOrigin,
    pub completion: oneshot::Receiver<Result<NotebookCellRun>>,
    pub started_at: Instant,
    pub cancellation: CancellationToken,
    pub automatic: bool,
}

impl NotebookCellExecution {
    #[cfg(test)]
    pub fn new(
        origin: ExecutionOrigin,
        completion: oneshot::Receiver<Result<NotebookCellRun>>,
        cancellation: CancellationToken,
        automatic: bool,
    ) -> Self {
        Self::with_started_at(origin, completion, cancellation, automatic, Instant::now())
    }

    pub fn with_started_at(
        origin: ExecutionOrigin,
        completion: oneshot::Receiver<Result<NotebookCellRun>>,
        cancellation: CancellationToken,
        automatic: bool,
        started_at: Instant,
    ) -> Self {
        Self {
            origin,
            completion,
            started_at,
            cancellation,
            automatic,
        }
    }
}

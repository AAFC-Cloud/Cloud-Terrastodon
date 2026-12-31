use super::NotebookCellApproval;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use eyre::Result;
use std::sync::mpsc;
use std::time::Instant;
use teamy_cancellation::CancellationToken;

pub(super) type NotebookCellPreflightResult = (
    NotebookCellApproval,
    String,
    CallerPrincipal,
    Option<CloudTerrastodonShellExpression>,
);

/// In-flight authorization preflight for a manual notebook cell run.
///
/// Tracking its start time and cancellation token lets the cell transition
/// immediately to the cancellable running state instead of disabling Play.
pub(super) struct NotebookCellPreflight {
    pub receiver: Option<mpsc::Receiver<Result<NotebookCellPreflightResult>>>,
    pub started_at: Instant,
    pub cancellation: CancellationToken,
}

impl NotebookCellPreflight {
    pub fn new(
        receiver: mpsc::Receiver<Result<NotebookCellPreflightResult>>,
        started_at: Instant,
        cancellation: CancellationToken,
    ) -> Self {
        Self {
            receiver: Some(receiver),
            started_at,
            cancellation,
        }
    }

    #[cfg(test)]
    pub fn recv(
        mut self,
    ) -> std::result::Result<Result<NotebookCellPreflightResult>, mpsc::RecvError> {
        self.receiver
            .take()
            .expect("preflight receiver should still be pending")
            .recv()
    }
}

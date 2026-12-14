use crate::NotebookId;
use crate::NotebookRun;
use facet::Facet;

/// Snapshot of a Notebook host session returned by CLI status and run controls.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookSessionStatus {
    pub notebook_id: NotebookId,
    /// Process hosting the live session.
    pub host_pid: u32,
    /// Coarse retained shell-memory estimate when the host can provide one.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub retained_shell_memory: Option<u64>,
    /// The run-all sequence or standalone cell run currently tracked by the host.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub run: Option<NotebookRun>,
    /// New deliveries and launches are held while running work finishes.
    pub paused: bool,
    /// No queued, running, awaiting-approval or background work remains.
    pub idle: bool,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub message: Option<String>,
}

impl NotebookSessionStatus {
    pub fn stopped(notebook_id: NotebookId) -> Self {
        Self {
            notebook_id,
            host_pid: std::process::id(),
            retained_shell_memory: None,
            run: None,
            paused: false,
            idle: true,
            message: None,
        }
    }
}

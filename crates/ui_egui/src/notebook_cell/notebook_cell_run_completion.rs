use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_shell::NotebookCellExecutionSummary;

/// Completed execution metadata emitted when a [`crate::notebook_cell::NotebookCell`] run finishes.
pub(crate) struct NotebookCellRunCompletion {
    pub summary: NotebookCellExecutionSummary,
    pub output: Option<CliOutput>,
}

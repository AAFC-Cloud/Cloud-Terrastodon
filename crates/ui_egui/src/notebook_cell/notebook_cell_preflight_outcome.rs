use super::notebook_cell_permissions::NotebookCellPermissions;
use cloud_terrastodon_shell::AgentShellStage;

/// Outcome of preflight authorization evaluation for a Notebook cell.
pub(crate) struct NotebookCellPreflightOutcome {
    pub permissions: NotebookCellPermissions,
    pub asking_stages: Vec<AgentShellStage>,
    pub ask_reason: Option<String>,
    pub denial_error: Option<String>,
}

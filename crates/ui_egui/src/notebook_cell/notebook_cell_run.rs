use super::notebook_cell_output::NotebookCellOutput;
use cloud_terrastodon_app::CliOutput;

/// A successful cell's output and its assignments to the notebook's variables.
pub(super) struct NotebookCellRun {
    pub command: String,
    pub output: NotebookCellOutput,
    pub assignments: Vec<(String, CliOutput)>,
    pub removals: Vec<String>,
}

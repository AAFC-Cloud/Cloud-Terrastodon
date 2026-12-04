use super::portal_shell_cell_output::PortalShellCellOutput;
use cloud_terrastodon_app::CliOutput;

/// A successful cell's output and its assignments to the notebook's variables.
pub(super) struct PortalShellCellRun {
    pub output: PortalShellCellOutput,
    pub assignments: Vec<(String, CliOutput)>,
}

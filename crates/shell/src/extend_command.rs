use crate::shell_row_program::ShellRowProgram;
use eyre::Result;
use facet::Facet;

/// Add or replace named fields on each input record.
#[derive(Clone, Facet)]
pub struct ExtendCommand {
    /// Comma-separated fields using `=` or `:`, for example { label: $_.name, count = 4 }.
    #[facet(figue::positional)]
    pub fields: Vec<String>,
}

impl ExtendCommand {
    pub(crate) fn program(&self) -> Result<ShellRowProgram> {
        ShellRowProgram::from_arguments(&self.fields)
    }
}

cloud_terrastodon_registry::register_agent_command!(ExtendCommand, ask_by_default: false, effects = []);

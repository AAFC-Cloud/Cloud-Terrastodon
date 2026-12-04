use crate::shell_row_program::ShellRowProgram;
use eyre::Result;
use facet::Facet;

/// Add or replace named fields on each input record.
#[derive(Facet)]
pub struct StandaloneShellExtendArgs {
    /// Comma-separated fields using `=` or `:`, for example { label: $_.name, count = 4 }.
    #[facet(figue::positional)]
    pub fields: Vec<String>,
}

impl StandaloneShellExtendArgs {
    pub(crate) fn program(&self) -> Result<ShellRowProgram> {
        ShellRowProgram::from_arguments(&self.fields)
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellExtendArgs, ask_by_default: false, effects = []);

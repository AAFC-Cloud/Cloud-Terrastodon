use crate::AgentShellCommand;
use crate::UiThemeSetArgs;
use eyre::Result;
use facet::Facet;

/// Manage Cloud Terrastodon's Light, Dark, or System UI theme.
#[derive(Debug, Facet)]
pub struct UiThemeArgs {
    #[facet(figue::subcommand)]
    pub command: UiThemeCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum UiThemeCommand {
    /// Update the global or per-window theme mode.
    Set(UiThemeSetArgs),
}

impl UiThemeArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            UiThemeCommand::Set(args) => AgentShellCommand::for_args(args),
        }
    }
}

use crate::AgentShellCommand;
use crate::UiSurfaceSetArgs;
use eyre::Result;
use facet::Facet;

/// Manage declarative UI action-surface visibility across Global, Window, and Tab scopes.
#[derive(Debug, Facet)]
pub struct UiSurfaceArgs {
    #[facet(figue::subcommand)]
    pub command: UiSurfaceCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum UiSurfaceCommand {
    /// Set or clear an action's visibility mode.
    Set(UiSurfaceSetArgs),
}

impl UiSurfaceArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            UiSurfaceCommand::Set(args) => AgentShellCommand::for_args(args),
        }
    }
}

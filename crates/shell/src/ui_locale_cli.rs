use crate::AgentShellCommand;
use crate::UiLocaleSetArgs;
use eyre::Result;
use facet::Facet;

/// Manage Cloud Terrastodon's display language (`en` / `fr`).
#[derive(Debug, Facet)]
pub struct UiLocaleArgs {
    #[facet(figue::subcommand)]
    pub command: UiLocaleCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum UiLocaleCommand {
    /// Update the global, per-window, or per-tab display locale.
    Set(UiLocaleSetArgs),
}

impl UiLocaleArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            UiLocaleCommand::Set(args) => AgentShellCommand::for_args(args),
        }
    }
}

use crate::AgentShellCommand;
use crate::shell_row_selection::ShellRowSelection;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use std::num::NonZeroUsize;
use teamy_cancellation::CancellationScope;

/// Take rows from the end of a list in their original order.
#[derive(Clone, Facet)]
pub struct LastCommand {
    /// Maximum number of rows to return from the end of the list.
    #[facet(figue::positional, default = NonZeroUsize::MIN)]
    pub count: NonZeroUsize,
}

impl LastCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {}", command.name, self.count), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("last requires a list from a previous command"))?;
        ShellRowSelection::range(
            input,
            |len| len.saturating_sub(self.count.get())..len,
            scope,
        )
        .wrap_err("last requires a list output")
    }
}

cloud_terrastodon_registry::register_agent_command!(LastCommand, effects = []);

use crate::AgentShellCommand;
use crate::shell_row_selection::ShellRowSelection;
use crate::shell_scalar_list::shell_list_values;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Reverse the order of a list's rows.
#[derive(Clone, Facet)]
pub struct ReverseCommand {}

impl ReverseCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input =
            input.ok_or_else(|| eyre!("reverse requires a list from a previous command"))?;
        ShellRowSelection::project(input, scope, |value| {
            let mut rows = shell_list_values(value, scope).wrap_err("reverse requires a list")?;
            rows.reverse();
            scope.bail_if_cancelled()?;
            Ok(((0..rows.len()).rev().collect(), rows))
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(ReverseCommand, effects = []);

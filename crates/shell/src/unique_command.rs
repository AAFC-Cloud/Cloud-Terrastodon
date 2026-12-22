use crate::AgentShellCommand;
use crate::shell_row_selection::ShellRowSelection;
use crate::shell_scalar_list::shell_list_values;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use std::collections::HashSet;
use teamy_cancellation::CancellationScope;

/// Remove duplicate rows while preserving the order of their first occurrences.
#[derive(Clone, Facet)]
pub struct UniqueCommand {}

impl UniqueCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("unique requires a list from a previous command"))?;
        ShellRowSelection::project(input, scope, |value| {
            let rows = shell_list_values(value, scope).wrap_err("unique requires a list")?;
            let mut seen = HashSet::new();
            let mut unique = Vec::new();
            let mut positions = Vec::new();
            for (index, row) in rows.iter().enumerate() {
                scope.bail_if_cancelled()?;
                if seen.insert(row) {
                    positions.push(index);
                    unique.push(row.clone());
                }
            }
            Ok((positions, unique))
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(UniqueCommand, effects = []);

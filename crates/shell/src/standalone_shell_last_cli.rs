use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;
use std::num::NonZeroUsize;
use teamy_cancellation::CancellationScope;

/// Take rows from the end of a list in their original order.
#[derive(Facet)]
pub struct StandaloneShellLastArgs {
    /// Maximum number of rows to return from the end of the list.
    #[facet(figue::positional, default = NonZeroUsize::MIN)]
    pub count: NonZeroUsize,
}

impl StandaloneShellLastArgs {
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
        input.project_facet_rows(|value| {
            let value = value.innermost_peek();
            if let Ok(dynamic) = value.get::<Value>()
                && let Some(rows) = dynamic.as_array()
            {
                return rows
                    .iter()
                    .skip(rows.len().saturating_sub(self.count.get()))
                    .map(|row| {
                        scope.bail_if_cancelled()?;
                        Ok(row.clone())
                    })
                    .collect::<Result<Vec<_>>>();
            }
            let rows = value
                .into_list_like()
                .wrap_err("last requires a list output")?;
            let start = rows.len().saturating_sub(self.count.get());
            (start..rows.len())
                .map(|index| {
                    scope.bail_if_cancelled()?;
                    let row = rows
                        .get(index)
                        .ok_or_else(|| eyre!("cannot read list row {}", index + 1))?;
                    peek_to_value(row).wrap_err("reading a row for the shell pipeline")
                })
                .collect::<Result<Vec<_>>>()
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellLastArgs, ask_by_default: false, effects = []);

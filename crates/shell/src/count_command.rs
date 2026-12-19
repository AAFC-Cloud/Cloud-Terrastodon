use crate::AgentShellCommand;
use crate::shell_stream::StreamCardinality;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::DisclosurePolicy;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use teamy_cancellation::CancellationScope;

/// Count the rows in a list.
#[derive(Clone, Facet)]
pub struct CountCommand {}

impl CountCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        _scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("count requires a list from a previous command"))?;
        let tainted = input.provenance().lineage().any(|v| v.predicate_tainted);
        let count = input.project_facet_rows(|value| {
            if let Ok(stream) = value.get::<StreamCardinality>() {
                return Ok(stream.rows());
            }
            let value = value.innermost_peek();
            if let Ok(dynamic) = value.get::<Value>()
                && let Some(rows) = dynamic.as_array()
            {
                return Ok(rows.len());
            }
            let rows = value
                .into_list_like()
                .wrap_err("count requires a list output")?;
            Ok(rows.len())
        })?;
        Ok(if tainted {
            count.with_disclosure(DisclosurePolicy::Hidden)
        } else {
            count.declassified("unfiltered cardinality")
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(CountCommand, ask_by_default: false, effects = []);

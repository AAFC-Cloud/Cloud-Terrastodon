use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use teamy_cancellation::CancellationScope;

/// Split text into trimmed, nonempty lines.
#[derive(Facet)]
pub struct StandaloneShellLinesArgs {}

impl StandaloneShellLinesArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let Some(input) = input else {
            bail!("lines requires text from a previous command");
        };
        input.project_facet(|value| {
            let value = value.innermost_peek();
            let text = value
                .as_str()
                .or_else(|| {
                    value
                        .get::<Value>()
                        .ok()?
                        .as_string()
                        .map(|text| text.as_str())
                })
                .ok_or_else(|| eyre!("lines requires text, found {}", value.shape()))?;
            let mut lines = Vec::new();
            for line in text.lines() {
                scope.bail_if_cancelled()?;
                let line = line.trim();
                if !line.is_empty() {
                    lines.push(line.to_owned());
                }
            }
            Ok(lines)
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellLinesArgs,
    ask_by_default: false,
    effects = [],
);

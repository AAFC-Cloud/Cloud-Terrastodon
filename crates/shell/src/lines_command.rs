use crate::AgentShellCommand;
use crate::shell_text::project_text;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Split text into trimmed, nonempty lines.
#[derive(Clone, Facet)]
pub struct LinesCommand {}

impl LinesCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        project_text(input, "lines", |text| {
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
    LinesCommand,
    ask_by_default: false,
    effects = [],
);

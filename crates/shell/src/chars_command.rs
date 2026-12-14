use crate::AgentShellCommand;
use crate::shell_text::project_text;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use teamy_cancellation::CancellationScope;

#[derive(Clone, Facet)]
pub struct CharsCommand {}

impl CharsCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        &self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        project_text(input, "chars", |text| {
            let mut chars = Vec::new();
            for ch in text.chars() {
                scope.bail_if_cancelled()?;
                chars.push(ch);
            }
            Ok(chars)
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(CharsCommand, ask_by_default: false, effects = []);

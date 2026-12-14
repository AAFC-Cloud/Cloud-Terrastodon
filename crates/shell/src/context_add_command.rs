use crate::AgentShellCommand;
use crate::ShellToolResults;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Append a quoted working note to model context.
#[derive(Facet)]
pub struct ContextAddCommand {
    #[facet(figue::positional)]
    pub note: String,
}

impl ContextAddCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {:?}", command.name, self.note), false))
    }

    pub(crate) fn invoke(self, results: &ShellToolResults) -> Result<CliOutput> {
        Ok(CliOutput::facet(results.context.add(self.note)?))
    }
}

cloud_terrastodon_registry::register_agent_command!(ContextAddCommand, ask_by_default: true, effects = [Write]);

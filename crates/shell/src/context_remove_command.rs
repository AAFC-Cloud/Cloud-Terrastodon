use crate::AgentShellCommand;
use crate::ShellToolResults;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Remove a completed tool exchange or note from model context by ID.
#[derive(Facet)]
pub struct ContextRemoveCommand {
    #[facet(figue::positional)]
    pub id: u64,
}

impl ContextRemoveCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {:?}", command.name, self.id), false))
    }

    pub(crate) fn invoke(self, results: &ShellToolResults) -> Result<CliOutput> {
        Ok(CliOutput::facet(results.context.remove(self.id)?))
    }
}

cloud_terrastodon_registry::register_agent_command!(ContextRemoveCommand, ask_by_default: true, effects = [Write]);

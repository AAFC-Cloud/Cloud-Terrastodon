use crate::AgentShellCommand;
use crate::ShellToolResults;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// Read a complete exchange by context ID.
#[derive(Facet)]
pub struct ContextShowCommand {
    #[facet(figue::positional)]
    pub id: u64,
}

impl ContextShowCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {:?}", command.name, self.id), false))
    }

    pub(crate) fn invoke(self, results: &ShellToolResults) -> Result<CliOutput> {
        Ok(CliOutput::facet(results.context.show(self.id)?))
    }
}

cloud_terrastodon_registry::register_agent_command!(ContextShowCommand, ask_by_default: false, effects = [Read]);

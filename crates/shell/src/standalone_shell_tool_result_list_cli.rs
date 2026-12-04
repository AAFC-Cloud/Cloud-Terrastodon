use crate::AgentShellCommand;
use crate::ShellToolResults;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

#[derive(Facet)]
pub struct StandaloneShellToolResultListArgs {}

impl StandaloneShellToolResultListArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(self, results: &ShellToolResults) -> Result<CliOutput> {
        Ok(CliOutput::facet(results.list()?))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellToolResultListArgs, ask_by_default: false, effects = [Read]);

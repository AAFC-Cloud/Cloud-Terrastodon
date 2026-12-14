use crate::AgentShellCommand;
use crate::ShellToolResults;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

/// List model context IDs and short previews.
#[derive(Facet)]
pub struct ContextListCommand {}

impl ContextListCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(self, results: &ShellToolResults) -> Result<CliOutput> {
        Ok(CliOutput::facet(results.context.list()?))
    }
}

cloud_terrastodon_registry::register_agent_command!(ContextListCommand, ask_by_default: false, effects = [Read]);

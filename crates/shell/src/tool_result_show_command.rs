use crate::AgentShellCommand;
use crate::ShellToolResults;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

#[derive(Facet)]
pub struct ToolResultShowCommand {
    /// The zero-based result index shown in the thread.
    #[facet(figue::positional)]
    pub index: usize,
}

impl ToolResultShowCommand {
    pub(crate) fn prepare(
        &self,
        results: &ShellToolResults,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        results.get(self.index)?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, format!("{} {}", command.name, self.index), false))
    }

    pub(crate) fn invoke(self, results: &ShellToolResults) -> Result<CliOutput> {
        results.get(self.index)
    }
}

cloud_terrastodon_registry::register_agent_command!(ToolResultShowCommand, ask_by_default: false, effects = [Read]);

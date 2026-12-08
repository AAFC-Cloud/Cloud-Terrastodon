use crate::AgentShellCommand;
use crate::ShellToolResults;
use crate::tool_result_list_command::ToolResultListCommand;
use crate::tool_result_show_command::ToolResultShowCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use facet::Facet;

/// Reuse previously recorded command results in the current chat thread.
#[derive(Facet)]
pub struct ToolResultCommand {
    #[facet(figue::subcommand)]
    pub command: ToolResultSubcommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum ToolResultSubcommand {
    /// List saved tool result indexes and types in the current thread.
    List(ToolResultListCommand),
    /// Retrieve a saved tool result for use in a pipeline without rerunning its command.
    Show(ToolResultShowCommand),
}

impl ToolResultCommand {
    pub(crate) fn prepare(
        &self,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        let Some(results) = tool_results else {
            bail!("tool-result commands require an active chat thread");
        };
        match &self.command {
            ToolResultSubcommand::List(args) => args.prepare(),
            ToolResultSubcommand::Show(args) => args.prepare(results),
        }
    }

    pub(crate) fn invoke(self, tool_results: Option<&ShellToolResults>) -> Result<CliOutput> {
        let Some(results) = tool_results else {
            bail!("tool-result commands require an active chat thread");
        };
        match self.command {
            ToolResultSubcommand::List(args) => args.invoke(results),
            ToolResultSubcommand::Show(args) => args.invoke(results),
        }
    }
}

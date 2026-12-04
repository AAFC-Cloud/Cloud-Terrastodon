use crate::AgentShellCommand;
use crate::ShellToolResults;
use crate::standalone_shell_tool_result_list_cli::StandaloneShellToolResultListArgs;
use crate::standalone_shell_tool_result_show_cli::StandaloneShellToolResultShowArgs;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use facet::Facet;

/// Reuse previously recorded command results in the current chat thread.
#[derive(Facet)]
pub struct StandaloneShellToolResultArgs {
    #[facet(figue::subcommand)]
    pub command: StandaloneShellToolResultCommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum StandaloneShellToolResultCommand {
    /// List saved tool result indexes and types in the current thread.
    List(StandaloneShellToolResultListArgs),
    /// Retrieve a saved tool result for use in a pipeline without rerunning its command.
    Show(StandaloneShellToolResultShowArgs),
}

impl StandaloneShellToolResultArgs {
    pub(crate) fn prepare(
        &self,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        let Some(results) = tool_results else {
            bail!("tool-result commands require an active chat thread");
        };
        match &self.command {
            StandaloneShellToolResultCommand::List(args) => args.prepare(),
            StandaloneShellToolResultCommand::Show(args) => args.prepare(results),
        }
    }

    pub(crate) fn invoke(self, tool_results: Option<&ShellToolResults>) -> Result<CliOutput> {
        let Some(results) = tool_results else {
            bail!("tool-result commands require an active chat thread");
        };
        match self.command {
            StandaloneShellToolResultCommand::List(args) => args.invoke(results),
            StandaloneShellToolResultCommand::Show(args) => args.invoke(results),
        }
    }
}

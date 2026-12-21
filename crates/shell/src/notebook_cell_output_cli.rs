use crate::AgentShellCommand;
use crate::NotebookCellOutputShowArgs;
use crate::NotebookStore;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect results retained by a live shell session.
#[derive(Debug, Clone, Facet)]
pub struct NotebookCellOutputArgs {
    #[facet(figue::subcommand)]
    pub command: NotebookCellOutputCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum NotebookCellOutputCommand {
    /// Read a previous result without rerunning its expression.
    Show(NotebookCellOutputShowArgs),
}

impl NotebookCellOutputArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            NotebookCellOutputCommand::Show(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) async fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        match self.command {
            NotebookCellOutputCommand::Show(args) => args.invoke(store, executor, variables).await,
        }
    }
}

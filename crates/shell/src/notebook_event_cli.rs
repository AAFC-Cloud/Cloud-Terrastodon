use crate::AgentShellCommand;
use crate::NotebookEventWatchArgs;
use crate::NotebookStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

#[derive(Debug, Clone, Facet)]
pub struct NotebookEventArgs {
    #[facet(figue::subcommand)]
    pub command: NotebookEventCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum NotebookEventCommand {
    /// Wait for changes and return the next actual events.
    Watch(NotebookEventWatchArgs),
}

impl NotebookEventArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            NotebookEventCommand::Watch(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        match &self.command {
            NotebookEventCommand::Watch(args) => args.static_source_shape(),
        }
    }

    pub(crate) async fn invoke(
        self,
        store: &NotebookStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        match self.command {
            NotebookEventCommand::Watch(args) => args.invoke(store, executor).await,
        }
    }
}

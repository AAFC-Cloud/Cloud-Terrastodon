use super::ModEventWatchArgs;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

#[derive(Debug, Clone, Facet)]
pub struct ModEventArgs {
    #[facet(figue::subcommand)]
    pub command: ModEventCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum ModEventCommand {
    /// Wait for a catalogue change and return the actual changes.
    Watch(ModEventWatchArgs),
}

impl ModEventArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            ModEventCommand::Watch(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        match &self.command {
            ModEventCommand::Watch(args) => args.static_source_shape(),
        }
    }

    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            ModEventCommand::Watch(args) => args.invoke(executor).await,
        }
    }
}

use crate::AgentShellCommand;
use crate::AgentWindowEventWatchArgs;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

#[derive(Debug, Facet)]
pub struct AgentWindowEventArgs {
    #[facet(figue::subcommand)]
    pub command: AgentWindowEventCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentWindowEventCommand {
    /// Wait for changes and return the next actual events.
    Watch(AgentWindowEventWatchArgs),
}

impl AgentWindowEventArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentWindowEventCommand::Watch(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        match &self.command {
            AgentWindowEventCommand::Watch(args) => args.static_source_shape(),
        }
    }

    pub(crate) async fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        match self.command {
            AgentWindowEventCommand::Watch(args) => args.invoke(scope).await,
        }
    }
}

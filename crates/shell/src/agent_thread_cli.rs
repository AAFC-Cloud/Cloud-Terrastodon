use crate::AgentChatThreadId;
use crate::AgentShellCommand;
use crate::AgentThreadRenameArgs;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Manage open Agent Chat threads.
#[derive(Debug, Facet)]
pub struct AgentThreadArgs {
    #[facet(figue::subcommand)]
    pub command: AgentThreadCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentThreadCommand {
    /// Rename an open Agent Chat thread by its ID.
    Rename(AgentThreadRenameArgs),
}

impl AgentThreadArgs {
    pub(crate) fn invoke(
        self,
        scope: &CancellationScope,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        match self.command {
            AgentThreadCommand::Rename(args) => args.invoke(scope, origin),
        }
    }

    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentThreadCommand::Rename(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn static_source_shape(&self) -> ShellPipelineShape {
        ShellPipelineShape::reflected(match &self.command {
            AgentThreadCommand::Rename(args) => args.static_source_shape(),
        })
    }

    pub(crate) fn rename_thread_id(&self) -> AgentChatThreadId {
        match &self.command {
            AgentThreadCommand::Rename(args) => args.thread_id,
        }
    }
}

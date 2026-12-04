use crate::AgentPromptSetArgs;
use crate::AgentPromptShowArgs;
use crate::AgentPromptStore;
use crate::AgentPromptTemplateArgs;
use crate::AgentShellCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Manage the system prompt for new Agent Chat threads.
#[derive(Debug, Facet)]
pub struct AgentPromptArgs {
    #[facet(figue::subcommand)]
    pub command: AgentPromptCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentPromptCommand {
    /// Show the current system prompt template.
    Show(AgentPromptShowArgs),
    /// Save the system prompt template for new threads.
    Set(AgentPromptSetArgs),
    /// Show the built-in system prompt template.
    Template(AgentPromptTemplateArgs),
}

impl AgentPromptArgs {
    pub(crate) fn invoke(
        self,
        scope: &CancellationScope,
        store: &AgentPromptStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        match self.command {
            AgentPromptCommand::Show(args) => args.invoke(store),
            AgentPromptCommand::Set(args) => args.invoke(scope, store),
            AgentPromptCommand::Template(args) => {
                ensure!(
                    origin == ExecutionOrigin::User,
                    "run ct agent prompt template from the CLI"
                );
                Ok(args.invoke())
            }
        }
    }

    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentPromptCommand::Show(args) => AgentShellCommand::for_args(args),
            AgentPromptCommand::Set(args) => AgentShellCommand::for_args(args),
            AgentPromptCommand::Template(_) => {
                bail!("run ct agent prompt template from the CLI");
            }
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        Some(ShellPipelineShape::reflected(match &self.command {
            AgentPromptCommand::Show(args) => args.static_source_shape(),
            AgentPromptCommand::Set(args) => args.static_source_shape(),
            AgentPromptCommand::Template(_) => return None,
        }))
    }
}

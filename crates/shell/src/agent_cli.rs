use crate::AgentApprovalStore;
use crate::AgentPromptArgs;
use crate::AgentShellCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Manage Agent Chat conversations, windows and instructions.
#[derive(Debug, Facet)]
pub struct AgentArgs {
    #[facet(figue::subcommand)]
    pub command: AgentCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentCommand {
    /// Manage durable Agent Chat conversations.
    Chat(crate::agent_chat::AgentChatArgs),
    /// Control an open Cloud Terrastodon window via local Vox RPC.
    Window(crate::AgentWindowArgs),
    /// Manage the instructions used by new Agent Chat threads.
    Prompt(AgentPromptArgs),
}

impl AgentArgs {
    pub async fn invoke_with_executor(
        self,
        executor: &cloud_terrastodon_execution::CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        self.invoke_in_workspace(executor, store, None).await
    }
    pub(crate) async fn invoke_in_workspace(
        self,
        executor: &cloud_terrastodon_execution::CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
        variables: Option<&crate::ShellVariables>,
    ) -> Result<CliOutput> {
        executor.cancellation().bail_if_cancelled()?;
        match self.command {
            AgentCommand::Window(crate::AgentWindowArgs {
                command: crate::agent_window_cli::AgentWindowCommand::Tab(args),
            }) => {
                let output =
                    Box::pin(args.invoke(executor.origin(), Some(executor.caller()))).await?;
                Ok(crate::AgentPromptShowArgs::output(output))
            }
            AgentCommand::Chat(args) => {
                Box::pin(args.invoke(store, executor.origin(), Some(executor), variables)).await
            }
            _ => {
                Box::pin(self.invoke_with_store(executor.cancellation(), store, executor.origin()))
                    .await
            }
        }
    }
    pub async fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        self.invoke_with_store(
            scope,
            &AgentApprovalStore::app_home(),
            ExecutionOrigin::User,
        )
        .await
    }

    pub(crate) async fn invoke_with_store(
        self,
        scope: &CancellationScope,
        store: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        scope.bail_if_cancelled()?;
        match self.command {
            AgentCommand::Chat(args) => Box::pin(args.invoke(store, origin, None, None)).await,
            AgentCommand::Window(args) => Box::pin(args.invoke(origin, scope)).await,
            AgentCommand::Prompt(args) => args.invoke(scope, &store.prompt_store(), origin),
        }
    }

    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentCommand::Chat(args) => args.prepare(),
            AgentCommand::Window(args) => args.prepare(),
            AgentCommand::Prompt(args) => args.prepare(),
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match &self.command {
            AgentCommand::Chat(args) => Some(ShellPipelineShape::reflected(args.shape())),
            AgentCommand::Window(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            AgentCommand::Prompt(args) => args.static_source_shape(),
        }
    }
}

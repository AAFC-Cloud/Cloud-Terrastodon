use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::AgentPromptArgs;
use crate::AgentRuleArgs;
use crate::AgentRuleCommand;
use crate::AgentShellCommand;
use crate::AgentThreadArgs;
use crate::ShellRuleExpression;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Manage Agent Chat threads, instructions, and command approval rules.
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
    /// Locate and inspect the user-configured Cloud Terrastodon checkout.
    Repo(crate::AgentRepoArgs),
    /// Control an open Cloud Terrastodon window via local Vox RPC.
    Window(crate::AgentWindowArgs),
    /// Manage the instructions used by new Agent Chat threads.
    Prompt(AgentPromptArgs),
    /// Work with approval rules for commands in Agent Chat pipelines.
    Rule(AgentRuleArgs),
    /// Manage open Agent Chat threads.
    Thread(AgentThreadArgs),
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
            AgentCommand::Repo(args) => args.invoke(store, origin),
            AgentCommand::Window(args) => args.invoke(origin, scope).await,
            AgentCommand::Prompt(args) => args.invoke(scope, &store.prompt_store(), origin),
            AgentCommand::Rule(args) => {
                ensure!(
                    origin == ExecutionOrigin::User
                        || !matches!(args.command, AgentRuleCommand::Review(_)),
                    "reviewing a rule requires the user"
                );
                args.invoke_with_store(scope, store, origin)
            }
            AgentCommand::Thread(args) => args.invoke(store, origin),
        }
    }

    pub(crate) fn prepare(
        &self,
        rule_change: &mut Option<ShellRuleExpression>,
    ) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentCommand::Chat(args) => args.prepare(),
            AgentCommand::Repo(args) => args.prepare(),
            AgentCommand::Window(args) => args.prepare(),
            AgentCommand::Prompt(args) => args.prepare(),
            AgentCommand::Rule(args) => args.prepare(rule_change),
            AgentCommand::Thread(args) => args.prepare(),
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match &self.command {
            AgentCommand::Chat(args) => Some(ShellPipelineShape::reflected(args.shape())),
            AgentCommand::Repo(_) => Some(ShellPipelineShape::reflected(String::SHAPE)),
            AgentCommand::Window(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            AgentCommand::Prompt(args) => args.static_source_shape(),
            AgentCommand::Rule(args) => Some(args.static_source_shape()),
            AgentCommand::Thread(args) => Some(args.static_source_shape()),
        }
    }

    pub(crate) fn rename_thread_id(&self) -> Option<AgentChatThreadId> {
        match &self.command {
            AgentCommand::Thread(args) => Some(args.rename_thread_id()),
            AgentCommand::Chat(_)
            | AgentCommand::Prompt(_)
            | AgentCommand::Rule(_)
            | AgentCommand::Repo(_)
            | AgentCommand::Window(_) => None,
        }
    }
}

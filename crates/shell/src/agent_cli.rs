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
    /// Manage the instructions used by new Agent Chat threads.
    Prompt(AgentPromptArgs),
    /// Work with approval rules for commands in Agent Chat pipelines.
    Rule(AgentRuleArgs),
    /// Manage open Agent Chat threads.
    Thread(AgentThreadArgs),
}

impl AgentArgs {
    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        self.invoke_with_store(
            scope,
            &AgentApprovalStore::app_home(),
            ExecutionOrigin::User,
        )
    }

    pub(crate) fn invoke_with_store(
        self,
        scope: &CancellationScope,
        store: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        match self.command {
            AgentCommand::Prompt(args) => args.invoke(scope, &store.prompt_store(), origin),
            AgentCommand::Rule(args) => {
                ensure!(
                    origin == ExecutionOrigin::User
                        || !matches!(args.command, AgentRuleCommand::Review(_)),
                    "reviewing a rule requires the user"
                );
                args.invoke_with_store(scope, store, origin)
            }
            AgentCommand::Thread(args) => args.invoke(scope, origin),
        }
    }

    pub(crate) fn prepare(
        &self,
        rule_change: &mut Option<ShellRuleExpression>,
    ) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentCommand::Prompt(args) => args.prepare(),
            AgentCommand::Rule(args) => args.prepare(rule_change),
            AgentCommand::Thread(args) => args.prepare(),
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match &self.command {
            AgentCommand::Prompt(args) => args.static_source_shape(),
            AgentCommand::Rule(args) => Some(args.static_source_shape()),
            AgentCommand::Thread(args) => Some(args.static_source_shape()),
        }
    }

    pub(crate) fn rename_thread_id(&self) -> Option<AgentChatThreadId> {
        match &self.command {
            AgentCommand::Thread(args) => Some(args.rename_thread_id()),
            AgentCommand::Prompt(_) | AgentCommand::Rule(_) => None,
        }
    }
}

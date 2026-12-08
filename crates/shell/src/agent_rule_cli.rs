use crate::AgentApprovalStore;
use crate::AgentRuleAddArgs;
use crate::AgentRuleListArgs;
use crate::AgentRuleReviewArgs;
use crate::AgentRuleTestArgs;
use crate::AgentShellCommand;
use crate::ShellRuleExpression;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Work with approval rules for commands in Agent Chat pipelines.
#[derive(Debug, Facet)]
pub struct AgentRuleArgs {
    #[facet(figue::subcommand)]
    pub command: AgentRuleCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentRuleCommand {
    /// List shipped and user rules with review states.
    List(AgentRuleListArgs),
    /// Propose a command rule for review.
    Add(AgentRuleAddArgs),
    /// Decide whether a rule revision is enabled.
    Review(AgentRuleReviewArgs),
    /// Review how current rules apply to a command or pipeline without running it.
    Test(AgentRuleTestArgs),
}

impl AgentRuleArgs {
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
            AgentRuleCommand::List(args) => args.invoke_with_store(store),
            AgentRuleCommand::Add(args) => args.invoke_with_store(scope, store, origin),
            AgentRuleCommand::Review(args) => args.invoke_with_store(scope, store),
            AgentRuleCommand::Test(args) => args.invoke_with_store(store),
        }
    }

    pub(crate) fn prepare(
        &self,
        rule_change: &mut Option<ShellRuleExpression>,
    ) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentRuleCommand::List(args) => AgentShellCommand::for_args(args),
            AgentRuleCommand::Add(args) => args.prepare(rule_change),
            AgentRuleCommand::Review(_) => {
                bail!("run ct agent rule review in the CLI or review the rule in Agent Chat");
            }
            AgentRuleCommand::Test(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn static_source_shape(&self) -> ShellPipelineShape {
        ShellPipelineShape::reflected(match &self.command {
            AgentRuleCommand::List(args) => args.static_source_shape(),
            AgentRuleCommand::Add(args) => args.static_source_shape(),
            AgentRuleCommand::Review(args) => args.static_source_shape(),
            AgentRuleCommand::Test(args) => args.static_source_shape(),
        })
    }
}

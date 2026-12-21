use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::RuleHistoryEntry;
use crate::RuleTestResult;
use crate::SafetyHistoryArgs;
use crate::SafetyPreflightArgs;
use crate::SafetyPreflightReport;
use crate::SafetyProfileArgs;
use crate::SafetyRuleArgs;
use crate::SafetyRuleCommand;
use crate::SafetyTestArgs;
use crate::ShellRuleExpression;
use crate::ShellVariables;
use crate::shell_children::ShellChildren;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Manage command execution and disclosure to models in notebooks and chats.
#[derive(Debug, Facet)]
pub struct SafetyArgs {
    #[facet(figue::subcommand)]
    pub command: SafetyCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum SafetyCommand {
    /// Inspect recent permission checks across notebooks and chats.
    History(SafetyHistoryArgs),
    /// Manage named profiles of execution and disclosure rules.
    Profile(SafetyProfileArgs),
    /// Inspect, propose, test and review rules within a profile.
    Rule(SafetyRuleArgs),
    /// Preview execution decisions, resources and deferred checks for a quoted expression.
    Preflight(SafetyPreflightArgs),
    /// Test execution and disclosure rules for a pipeline or quoted command without running it.
    Test(SafetyTestArgs),
}

impl SafetyArgs {
    pub async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        self.invoke_in_workspace(executor, store, None, ShellChildren::Leaf)
            .await
    }

    pub(crate) async fn invoke_in_workspace(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
        variables: Option<&ShellVariables>,
        children: ShellChildren,
    ) -> Result<CliOutput> {
        match self.command {
            SafetyCommand::History(args) => args.invoke(store),
            SafetyCommand::Profile(args) => {
                args.invoke(executor.cancellation(), store, executor.origin())
            }
            SafetyCommand::Rule(mut args) => {
                if let Some(workspace) = variables {
                    args.inherit_profile(&workspace.rule_profile);
                }
                args.invoke_with_store(executor.cancellation(), store, executor.origin())
            }
            SafetyCommand::Preflight(args) => {
                Box::pin(args.invoke(executor, variables, store)).await
            }
            SafetyCommand::Test(args) => {
                Box::pin(args.invoke(executor, store, variables, children)).await
            }
        }
    }

    pub(crate) fn prepare(
        &self,
        rule_change: &mut Option<ShellRuleExpression>,
    ) -> Result<&'static AgentShellCommand> {
        match &self.command {
            SafetyCommand::History(args) => AgentShellCommand::for_args(args),
            SafetyCommand::Profile(args) => args.prepare(),
            SafetyCommand::Rule(args) => args.prepare(rule_change),
            SafetyCommand::Preflight(args) => AgentShellCommand::for_args(args),
            SafetyCommand::Test(args) => AgentShellCommand::for_args(args),
        }
    }

    /// Only a piped `safety test` consumes the preceding stages as a plan.
    /// Reject ambiguous previews before any stage can run.
    pub(crate) fn tests_pipeline(&self, has_preceding_commands: bool) -> Result<bool> {
        match &self.command {
            SafetyCommand::Test(args) => {
                ensure!(
                    has_preceding_commands || args.expression.is_some(),
                    "Pipe a command into safety test or supply one quoted expression"
                );
                ensure!(
                    !has_preceding_commands || args.expression.is_none(),
                    "Choose either a pipeline or a quoted expression for safety test"
                );
                Ok(has_preceding_commands)
            }
            SafetyCommand::Preflight(_)
            | SafetyCommand::Rule(SafetyRuleArgs {
                command: SafetyRuleCommand::Test(_),
            }) => {
                ensure!(
                    !has_preceding_commands,
                    "This preview takes an explicit command. Use `| safety test` to check the preceding pipeline without running it"
                );
                Ok(false)
            }
            SafetyCommand::History(_) | SafetyCommand::Profile(_) | SafetyCommand::Rule(_) => {
                Ok(false)
            }
        }
    }

    pub(crate) fn static_source_shape(&self) -> ShellPipelineShape {
        match &self.command {
            SafetyCommand::History(_) => {
                ShellPipelineShape::reflected(Vec::<RuleHistoryEntry>::SHAPE)
            }
            SafetyCommand::Profile(args) => args.static_source_shape(),
            SafetyCommand::Rule(args) => args.static_source_shape(),
            SafetyCommand::Preflight(_) => {
                ShellPipelineShape::reflected(SafetyPreflightReport::SHAPE)
            }
            SafetyCommand::Test(_) => ShellPipelineShape::reflected(Vec::<RuleTestResult>::SHAPE),
        }
    }
}

cloud_terrastodon_registry::register_thing!(SafetyArgs);

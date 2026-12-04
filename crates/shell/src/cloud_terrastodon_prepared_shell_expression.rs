use crate::AgentApprovalPolicy;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::AgentShellStage;
use crate::AgentShellStageEvaluation;
use crate::CloudTerrastodonStandaloneShellCommand;
use crate::ShellVariables;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;

/// A shell expression whose execution plan is ready for review.
pub struct CloudTerrastodonPreparedShellExpression {
    pub(crate) execution: ShellExecutionPlan,
    pub(crate) stages: Vec<AgentShellStage>,
    pub(crate) needs_work_cache: bool,
}

impl CloudTerrastodonPreparedShellExpression {
    pub fn stages(&self) -> &[AgentShellStage] {
        &self.stages
    }

    pub fn approval_evaluations(
        &self,
        policy: &AgentApprovalPolicy,
    ) -> Result<Vec<AgentShellStageEvaluation>> {
        self.stages
            .iter()
            .map(|stage| stage.evaluate(policy))
            .collect()
    }

    pub fn needs_work_cache(&self) -> bool {
        self.needs_work_cache
    }

    /// Return the account sign-in the GUI can launch after confirming the command.
    pub fn agent_account_sign_in(&self) -> Option<AgentAccountSignIn> {
        match &self.execution {
            ShellExecutionPlan::AgentAccountSignIn(sign_in) => Some(*sign_in),
            _ => None,
        }
    }

    /// Require each title mutation to target the thread that owns this agent turn.
    pub fn ensure_chat_thread_access(&self, thread_id: Option<AgentChatThreadId>) -> Result<()> {
        if let ShellExecutionPlan::Pipeline { commands, .. } = &self.execution {
            for command in commands {
                if let CloudTerrastodonStandaloneShellCommand::Agent(args) = &command.command
                    && let Some(target) = args.rename_thread_id()
                {
                    ensure!(
                        thread_id == Some(target),
                        "an agent can rename only its active chat thread"
                    );
                }
            }
        }
        Ok(())
    }

    /// Workspace variables assigned by the commands this plan will execute.
    pub fn assigned_variable_names(&self) -> impl Iterator<Item = &str> {
        let commands = match &self.execution {
            ShellExecutionPlan::Pipeline { commands, .. } => commands.as_slice(),
            ShellExecutionPlan::Describe { .. } | ShellExecutionPlan::AgentAccountSignIn(_) => &[],
        };
        commands
            .iter()
            .filter_map(|command| match &command.command {
                CloudTerrastodonStandaloneShellCommand::Variable(args) => args.assignment_name(),
                _ => None,
            })
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.invoke_with_rule_store(
            executor,
            &AgentApprovalStore::for_demo_scope(
                executor.account_scope().map(|scope| scope.account_id()),
            ),
        )
        .await
    }

    /// Invoke the pipeline using the supplied store for rule inspection and edits.
    pub async fn invoke_with_rule_store(
        self,
        executor: &CloudTerrastodonExecutor,
        rule_store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        self.invoke_with_chat_thread(executor, rule_store, None)
            .await
    }

    /// Invoke an agent pipeline with access to its current chat thread's title.
    pub async fn invoke_with_chat_thread(
        self,
        executor: &CloudTerrastodonExecutor,
        rule_store: &AgentApprovalStore,
        thread_id: Option<AgentChatThreadId>,
    ) -> Result<CliOutput> {
        self.invoke_in(
            executor,
            rule_store,
            ShellVariableAccess::Unavailable,
            thread_id,
        )
        .await
    }

    /// Evaluate a notebook cell with a read-only snapshot of the user's variables.
    pub async fn invoke_with_variables(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: &ShellVariables,
    ) -> Result<CliOutput> {
        self.invoke_in(
            executor,
            &AgentApprovalStore::for_demo_scope(
                executor.account_scope().map(|scope| scope.account_id()),
            ),
            ShellVariableAccess::ReadOnly(variables),
            None,
        )
        .await
    }

    /// Run a human shell pipeline that can assign local workspace variables.
    pub async fn invoke_with_variables_mut(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: &mut ShellVariables,
    ) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User,
            "Workspace assignments require a human shell session"
        );
        self.invoke_in(
            executor,
            &AgentApprovalStore::for_demo_scope(
                executor.account_scope().map(|scope| scope.account_id()),
            ),
            ShellVariableAccess::Writable(variables),
            None,
        )
        .await
    }

    async fn invoke_in(
        self,
        executor: &CloudTerrastodonExecutor,
        rule_store: &AgentApprovalStore,
        mut variables: ShellVariableAccess<'_>,
        thread_id: Option<AgentChatThreadId>,
    ) -> Result<CliOutput> {
        if executor.origin() == ExecutionOrigin::Agent {
            self.ensure_chat_thread_access(thread_id)?;
        }
        let (commands, tool_results, mut input) = match self.execution {
            ShellExecutionPlan::AgentAccountSignIn(_) => {
                eyre::bail!("Agent account sign-in requires the Agent Chat window");
            }
            ShellExecutionPlan::Pipeline {
                commands,
                tool_results,
                input,
            } => (commands, tool_results, input),
            ShellExecutionPlan::Describe {
                input,
                depth,
                format,
            } => {
                executor.cancellation().bail_if_cancelled()?;
                let output = CliOutput::facet(input.describe(depth, executor.cancellation())?);
                return Ok(match format {
                    Some(format) => output.with_presentation(format),
                    None => output,
                });
            }
        };
        for (index, (command, stage)) in commands.into_iter().zip(&self.stages).enumerate() {
            executor.cancellation().bail_if_cancelled()?;
            let output = command
                .invoke(
                    executor,
                    input,
                    tool_results.as_ref(),
                    rule_store,
                    &mut variables,
                )
                .await
                .wrap_err_with(|| {
                    format!("Executing shell stage {} (`{}`)", index + 1, stage.command)
                })?;
            if output.is_failure() {
                // Keep the failing command's output and deferred error for emission.
                return Ok(output);
            }
            input = Some(output);
        }
        input.ok_or_else(|| eyre!("the shell pipeline contained no commands"))
    }
}

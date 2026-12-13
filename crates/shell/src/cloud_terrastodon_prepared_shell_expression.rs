use crate::AgentApprovalPolicy;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::AgentShellStage;
use crate::AgentShellStageEvaluation;
use crate::ShellCommand;
use crate::ShellInvocationApproval;
use crate::ShellStageGlobalArgs;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_pipeline_source::ShellPipelineSource;
use crate::shell_stage_command::ShellStageCommand;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::ScopedStopAfterGuard;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_cli::NotebookAccountSignIn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::borrow::Cow;
use std::sync::Arc;
use tracing::Instrument;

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
        if let ShellExecutionPlan::Pipeline {
            commands,
            following,
            ..
        } = &self.execution
        {
            for command in commands {
                if let Some(ShellCommand::Agent(args)) = command.shell_command()
                    && let Some(target) = args.rename_thread_id()
                {
                    ensure!(
                        thread_id == Some(target),
                        "an agent can rename only its active chat thread"
                    );
                }
            }
            for next in following {
                next.ensure_chat_thread_access(thread_id)?;
            }
        }
        Ok(())
    }

    /// Workspace variables assigned by the commands this plan will execute.
    pub fn assigned_variable_names(&self) -> impl Iterator<Item = &str> {
        fn collect<'a>(
            expression: &'a CloudTerrastodonPreparedShellExpression,
            out: &mut Vec<&'a str>,
        ) {
            if let ShellExecutionPlan::Pipeline {
                commands,
                following,
                ..
            } = &expression.execution
            {
                for command in commands {
                    if let Some(ShellCommand::Variable(args)) = command.shell_command()
                        && let Some(name) = args.assignment_name()
                    {
                        out.push(name);
                    }
                }
                for next in following {
                    collect(next, out);
                }
            }
        }
        let mut names = Vec::new();
        collect(self, &mut names);
        names.into_iter()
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
            None,
        )
        .await
    }

    /// Invoke a reviewed agent pipeline and review any target bound during execution.
    pub async fn invoke_with_agent_review(
        self,
        executor: &CloudTerrastodonExecutor,
        rule_store: &AgentApprovalStore,
        thread_id: Option<AgentChatThreadId>,
        reviewer: &dyn ShellInvocationApproval,
    ) -> Result<CliOutput> {
        self.invoke_in(
            executor,
            rule_store,
            ShellVariableAccess::Unavailable,
            thread_id,
            Some(reviewer),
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
            None,
        )
        .await
    }

    pub(crate) fn invoke_in<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        mut variables: ShellVariableAccess<'a>,
        thread_id: Option<AgentChatThreadId>,
        reviewer: Option<&'a dyn ShellInvocationApproval>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            // A prepared cell can outlive a catalogue change or a long review.
            if let Some(snapshot) = crate::mod_catalogue::live_catalogue()? {
                for stage in &self.stages {
                    stage.require_active(&snapshot)?;
                }
            }
            if executor.origin() == ExecutionOrigin::Agent {
                self.ensure_chat_thread_access(thread_id)?;
                ensure!(
                    reviewer.is_some()
                        || !self
                            .stages
                            .iter()
                            .any(|stage| stage.will_execute && stage.needs_pipeline_input),
                    "agent pipelines with input-bound targets require a reviewer"
                );
            }
            let (commands, stage_count, tool_results, source, admit, following) =
                match self.execution {
                    ShellExecutionPlan::AgentAccountSignIn(_) => {
                        eyre::bail!("Agent account sign-in requires the Agent Chat window");
                    }
                    ShellExecutionPlan::NotebookAccountSignIn(sign_in) => {
                        return Ok(Self::notebook_account_sign_in_output(sign_in));
                    }
                    ShellExecutionPlan::Pipeline {
                        commands,
                        stage_count,
                        tool_results,
                        source,
                        admit,
                        following,
                    } => (
                        commands,
                        stage_count,
                        tool_results,
                        source,
                        admit,
                        following,
                    ),
                };
            let mut input = match source {
                ShellPipelineSource::Input(input) => input,
                ShellPipelineSource::Inspection(evaluate) => {
                    executor.cancellation().bail_if_cancelled()?;
                    Some(evaluate(executor.cancellation())?)
                }
            };
            let first_command = stage_count - commands.len();
            let stages = self.stages[..stage_count]
                .iter()
                .enumerate()
                .skip(first_command);
            for (mut command, (index, stage)) in commands.into_iter().zip(stages) {
                executor.cancellation().bail_if_cancelled()?;
                let stage = if stage.needs_pipeline_input {
                    let value = input.take().ok_or_else(|| {
                        eyre!(
                            "shell stage {} (`{}`) requires pipeline input",
                            index + 1,
                            stage.command
                        )
                    })?;
                    let mut bound = command
                        .bind_pipeline_input(&value, stage, index + 1)
                        .wrap_err_with(|| {
                            format!("Binding shell stage {} (`{}`)", index + 1, stage.command)
                        })?;
                    command
                        .prepare_stage(&mut bound, index + 1, executor, tool_results.as_ref())
                        .await?;
                    if let Some(admit) = admit {
                        admit(&bound)?;
                    }
                    if executor.origin() == ExecutionOrigin::Agent {
                        let reviewer = reviewer
                            .ok_or_else(|| eyre!("agent pipeline input requires review"))?;
                        reviewer.approve(&bound, executor).await?;
                        executor.cancellation().bail_if_cancelled()?;
                    }
                    Cow::Owned(bound)
                } else {
                    Cow::Borrowed(stage)
                };
                let invocation_executor = stage
                    .invocation_plan
                    .clone()
                    .map(|plan| executor.with_approved_invocation(plan))
                    .transpose()?;
                let stage_executor = match reviewer {
                    Some(reviewer) if executor.origin() == ExecutionOrigin::Agent => {
                        Some(reviewer.stage_executor(
                            &stage,
                            invocation_executor.as_ref().unwrap_or(executor),
                        )?)
                    }
                    _ => invocation_executor,
                };
                if let Some(snapshot) = crate::mod_catalogue::live_catalogue()? {
                    stage.require_active(&snapshot)?;
                }
                let output = Self::invoke_stage_with_global_args(
                    stage_executor.as_ref().unwrap_or(executor),
                    &stage.command,
                    &stage.global_args,
                    command,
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
            let mut last =
                input.ok_or_else(|| eyre!("the shell pipeline contained no commands"))?;
            for next in following {
                executor.cancellation().bail_if_cancelled()?;
                last = next
                    .invoke_in(
                        executor,
                        rule_store,
                        variables.reborrow(),
                        thread_id,
                        reviewer,
                    )
                    .await?;
                if last.is_failure() {
                    return Ok(last);
                }
            }
            Ok(last)
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Stage execution passes the explicit executor, command, cancellation bounds, input, and workspace handles."
    )]
    async fn invoke_stage_with_global_args(
        executor: &CloudTerrastodonExecutor,
        stage_command: &str,
        global_args: &ShellStageGlobalArgs,
        command: ShellStageCommand,
        input: Option<CliOutput>,
        tool_results: Option<&ShellToolResults>,
        rule_store: &AgentApprovalStore,
        variables: &mut ShellVariableAccess<'_>,
    ) -> Result<CliOutput> {
        let stop_after_duration = global_args.parsed_duration()?;
        let stop_after_pattern = global_args.stop_after.as_deref();
        if stop_after_duration.is_none() && stop_after_pattern.is_none() {
            return command
                .invoke(executor, input, tool_results, rule_store, variables)
                .await;
        }
        let run_with_span_stop = move |stage_executor: CloudTerrastodonExecutor| async move {
            let Some(pattern) = stop_after_pattern else {
                let output = command
                    .invoke(&stage_executor, input, tool_results, rule_store, variables)
                    .await?;
                stage_executor.cancellation().bail_if_cancelled()?;
                return eyre::Ok(output);
            };
            let (token, work) = stage_executor.cancellable_child_scope(move |child| async move {
                let output = command
                    .invoke(&child, input, tool_results, rule_store, variables)
                    .await?;
                child.cancellation().bail_if_cancelled()?;
                eyre::Ok(output)
            });
            let guard = ScopedStopAfterGuard::new(
                pattern,
                Arc::new(move |reason| token.request_cancel(reason)),
            );
            let span = guard.span();
            let result = work.instrument(span).await;
            drop(guard);
            result
        };
        if let Some(duration) = stop_after_duration {
            let label = global_args
                .stop_after_duration
                .as_deref()
                .unwrap_or_default();
            executor
                .with_stop_after_duration(duration, label, stage_command, run_with_span_stop)
                .await
        } else {
            run_with_span_stop(executor.clone()).await
        }
    }

    fn notebook_account_sign_in_output(sign_in: NotebookAccountSignIn) -> CliOutput {
        CliOutput::facet_with_text(sign_in, |sign_in, writer, _| {
            let authentication = sign_in.authentication();
            let action = if sign_in.reauthenticate {
                "reauthenticate"
            } else {
                "sign in to"
            };
            let method = if sign_in.uses_device_code() {
                format!("{}, device code", authentication.auth_source)
            } else {
                authentication.auth_source.to_string()
            };
            write!(
                writer,
                "Open the Accounts page to {action} {} (tenant {}, {method}).",
                sign_in.alias, authentication.tenant_id,
            )?;
            Ok(())
        })
    }
}

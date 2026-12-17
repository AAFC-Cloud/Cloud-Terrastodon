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
use crate::shell_scope_guard::ShellScopeGuard;
use crate::shell_stage_command::ShellStageCommand;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::ScopedStopAfterGuard;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_cli::NotebookAccountSignIn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ProvenanceSource;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::sync::Arc;
use tracing::Instrument;

/// A shell expression whose execution plan is ready for review.
pub struct CloudTerrastodonPreparedShellExpression {
    pub(crate) execution: ShellExecutionPlan,
    pub(crate) stages: Vec<AgentShellStage>,
    pub(crate) needs_work_cache: bool,
}

impl CloudTerrastodonPreparedShellExpression {
    pub fn is_background(&self) -> bool {
        matches!(&self.execution,ShellExecutionPlan::Pipeline{commands,..} if commands.iter().any(|c|matches!(c.shell_command(),Some(ShellCommand::Background(_)))))
    }

    pub fn unset_variable_names(&self) -> Vec<String> {
        let mut names = vec![];
        if let ShellExecutionPlan::Pipeline {
            commands,
            following,
            ..
        } = &self.execution
        {
            for command in commands {
                if let Some(ShellCommand::Variable(args)) = command.shell_command()
                    && let crate::variable_command::VariableSubcommand::Unset(args) = &args.command
                {
                    names.push(args.name.trim().to_owned());
                }
            }
            for stmt in following {
                names.extend(stmt.unset_variable_names());
            }
        }
        names
    }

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

    /// Check chat boundaries before any pipeline stage executes.
    pub fn ensure_chat_thread_access(&self, thread_id: Option<AgentChatThreadId>) -> Result<()> {
        self.check_chat_access(thread_id, None)
    }
    pub(crate) fn check_chat_access(
        &self,
        thread_id: Option<AgentChatThreadId>,
        store: Option<&AgentApprovalStore>,
    ) -> Result<()> {
        use crate::ShellRuleEngine;
        use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
        let context = OperationAuthorizationScopeContext {
            thread_id: thread_id.map(|id| id.to_string()),
            ..Default::default()
        };
        for stage in &self.stages {
            ShellRuleEngine::check_chat_scope(
                &stage.to_decision_request(ExecutionOrigin::Agent, context.clone()),
                store,
            )?;
        }
        if let ShellExecutionPlan::Pipeline { following, .. } = &self.execution {
            for next in following {
                next.check_chat_access(thread_id, store)?;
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
        variables: ShellVariableAccess<'a>,
        thread_id: Option<AgentChatThreadId>,
        reviewer: Option<&'a dyn ShellInvocationApproval>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let mut guard = ShellScopeGuard::new(variables);
            self.invoke_statement(
                executor,
                rule_store,
                guard.access.reborrow(),
                thread_id,
                reviewer,
            )
            .await
        })
    }
    fn invoke_statement<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        variables: ShellVariableAccess<'a>,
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
                self.check_chat_access(thread_id, Some(rule_store))?;
                ensure!(
                    reviewer.is_some()
                        || !self
                            .stages
                            .iter()
                            .any(|stage| stage.will_execute && stage.needs_pipeline_input),
                    "agent pipelines with input-bound targets require a reviewer"
                );
            }
            let stream_output = matches!(&self.execution,
                ShellExecutionPlan::Pipeline { commands, following, .. }
                if following.is_empty() && commands.iter().any(ShellStageCommand::streams_rows)
            );
            if self.is_background() || stream_output && crate::shell_stream::has_handler() {
                ensure!(
                    !self.is_background() || crate::shell_stream::persistent_handler(),
                    "background needs a persistent session with a job owner"
                );
                ensure!(
                    self.assigned_variable_names().count() <= 1
                        && matches!(&self.execution,ShellExecutionPlan::Pipeline{following,..} if following.is_empty()),
                    "background requires a single pipeline with at most one assignment"
                );
                let index = variables
                    .read()
                    .map(|v| v.streams.clone())
                    .unwrap_or_default();
                let shape = match &self.execution {
                    ShellExecutionPlan::Pipeline { output_shape, .. } => output_shape.clone(),
                    _ => None,
                };
                let name = self
                    .stages
                    .first()
                    .map(|s| s.command.clone())
                    .unwrap_or_default();
                return crate::shell_stream::run(executor, index, name, shape, move |child| {
                    Box::pin(async move {
                        self.execute_stages(&child, rule_store, variables, thread_id, reviewer)
                            .await
                    })
                })
                .await;
            }
            self.execute_stages(executor, rule_store, variables, thread_id, reviewer)
                .await
        })
    }

    fn execute_stages<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        mut variables: ShellVariableAccess<'a>,
        thread_id: Option<AgentChatThreadId>,
        reviewer: Option<&'a dyn ShellInvocationApproval>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let (mut commands, stage_count, tool_results, source, admit, following) =
                match self.execution {
                    ShellExecutionPlan::AgentAccountSignIn(_) => {
                        eyre::bail!("Agent account sign-in requires the Agent Chat window");
                    }
                    ShellExecutionPlan::NotebookAccountSignIn(sign_in) => {
                        return Ok(Self::notebook_account_sign_in_output(sign_in));
                    }
                    ShellExecutionPlan::Pipeline {
                        commands,
                        output_shape: _,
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
            // A producer with downstream operators gets its own history. This
            // keeps raw provider rows out of the final display and lets first
            // release a continuous capture before it completes.
            let first = stage_count - commands.len();
            if commands.len() > 1
                && commands[0].streams_rows()
                && commands[1..].iter().any(|c| {
                    !matches!(
                        c.shell_command(),
                        Some(ShellCommand::Variable(_) | ShellCommand::Background(_))
                    )
                })
            {
                let head = commands.remove(0);
                let shape = head.static_source_shape();
                let name = self.stages[first].command.clone();
                let producer = Self {
                    execution: ShellExecutionPlan::Pipeline {
                        commands: vec![head],
                        output_shape: shape.clone(),
                        stage_count: first + 1,
                        tool_results: tool_results.clone(),
                        source,
                        admit,
                        following: vec![],
                    },
                    stages: self.stages[..=first].to_vec(),
                    needs_work_cache: self.needs_work_cache,
                };
                let index = variables
                    .read()
                    .map(|v| v.streams.clone())
                    .unwrap_or_default();
                let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
                let start = crate::with_stream_handler(
                    move |value| {
                        let _ = send.send(value);
                    },
                    crate::shell_stream::run(executor, index, name, shape, move |child| {
                        Box::pin(async move {
                            producer
                                .execute_stages(
                                    &child,
                                    rule_store,
                                    ShellVariableAccess::Unavailable,
                                    thread_id,
                                    reviewer,
                                )
                                .await
                        })
                    }),
                );
                let consume = async move {
                    let handle = receive
                        .recv()
                        .await
                        .ok_or_else(|| eyre!("stream did not start"))?;
                    let tail = Self {
                        execution: ShellExecutionPlan::Pipeline {
                            commands,
                            output_shape: None,
                            stage_count,
                            tool_results,
                            source: ShellPipelineSource::Input(Some(Box::new(handle))),
                            admit,
                            following,
                        },
                        stages: self.stages,
                        needs_work_cache: self.needs_work_cache,
                    };
                    tail.execute_stages(executor, rule_store, variables, thread_id, reviewer)
                        .await
                };
                let (producer, consumer) = tokio::join!(start, consume);
                producer?.into_result()?;
                return consumer;
            }
            let mut input = match source {
                ShellPipelineSource::Input(input) => input.map(|value| *value),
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
            let mut pending = crate::stream_pipeline::StreamPipeline::default();
            for (mut command, (index, stage)) in commands.into_iter().zip(stages) {
                if let Some(live) = input.as_ref().and_then(crate::shell_stream::handle)
                    && !pending.can_queue(command.shell_command())
                    && (!pending.is_empty()
                        || !matches!(
                            command.shell_command(),
                            Some(
                                ShellCommand::Variable(_)
                                    | ShellCommand::Snapshot(_)
                                    | ShellCommand::Cancel(_)
                            )
                        ))
                {
                    let publish = matches!(
                        command.shell_command(),
                        Some(ShellCommand::Background(_) | ShellCommand::Variable(_))
                    );
                    input = Some(
                        pending
                            .drain(live, executor, variables.read(), publish)
                            .await?,
                    );
                }
                executor.cancellation().bail_if_cancelled()?;
                let mut stage = stage.clone();
                stage.bind_variables(variables.read())?;
                if let Some(value) = &input {
                    stage.bind_metadata(executor, value)?;
                }
                let stage = if stage.needs_pipeline_input {
                    let value = input.take().ok_or_else(|| {
                        eyre!(
                            "shell stage {} (`{}`) requires pipeline input",
                            index + 1,
                            stage.command
                        )
                    })?;
                    let mut bound = command
                        .bind_pipeline_input(&value, &stage, index + 1)
                        .wrap_err_with(|| {
                            format!("Binding shell stage {} (`{}`)", index + 1, stage.command)
                        })?;
                    bound.global_args = stage.global_args.clone();
                    bound.argument_provenance.extend(stage.argument_provenance);
                    bound.pipeline_input = stage.pipeline_input;
                    bound.mark_bound_arguments()?;
                    command
                        .prepare_stage(&mut bound, index + 1, executor, tool_results.as_ref())
                        .await?;
                    if let Some(admit) = admit {
                        admit(&bound)?;
                    }
                    if executor.origin() == ExecutionOrigin::Agent {
                        let reviewer = reviewer
                            .ok_or_else(|| eyre!("agent pipeline input requires review"))?;
                        let arguments = match &command {
                            ShellStageCommand::Foreign(_) => vec![
                                value
                                    .peek_facet()
                                    .and_then(|v| v.innermost_peek().as_str())
                                    .ok_or_else(|| eyre!("Missing bound text"))?
                                    .to_owned(),
                            ],
                            _ => command
                                .bound_arguments(&bound.command)?
                                .into_iter()
                                .map(|v| v.into_string().map_err(|_| eyre!("Invalid command text")))
                                .collect::<Result<Vec<_>>>()?,
                        };
                        reviewer.approve(&bound, arguments, executor).await?;
                        executor.cancellation().bail_if_cancelled()?;
                    }
                    bound
                } else {
                    stage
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
                // ForeignInvocation checks its pinned key against the dispatch
                // snapshot and reuses it through the provider handshake.
                if !matches!(command, ShellStageCommand::Foreign(_))
                    && let Some(snapshot) = crate::mod_catalogue::live_catalogue()?
                {
                    stage.require_active(&snapshot)?;
                }
                // Typed operations and external providers already consume their
                // permit at executor admission. Direct leaves need one check here.
                let dispatch = stage_executor.as_ref().unwrap_or(executor);
                let request = stage.decision_for_executor(dispatch);
                let disclosure = matches!(command.shell_command(), Some(ShellCommand::Disclose(_)));
                let count = matches!(command.shell_command(), Some(ShellCommand::Count(_)));
                let filter = matches!(
                    command.shell_command(),
                    Some(
                        ShellCommand::Where(_)
                            | ShellCommand::WhereVariant(_)
                            | ShellCommand::Find(_)
                            | ShellCommand::Unique(_)
                            | ShellCommand::SetDiff(_)
                    )
                );
                let mut lineage = stage.lineage();
                if let Some(ShellCommand::Select(select)) = command.shell_command()
                    && let [path] = select.fields.as_slice()
                    && select.each.is_none()
                    && !path.is_empty()
                    && path.chars().all(|c| c.is_alphanumeric() || c == '_')
                {
                    lineage =
                        lineage.with_source(ProvenanceSource::Projection { path: path.clone() });
                }
                if filter && lineage.has_hidden_content() {
                    lineage = lineage.mark_hidden().mark_predicate_tainted();
                }
                if disclosure
                    || (dispatch.origin() == ExecutionOrigin::Agent
                        && matches!(command.shell_command(), Some(ShellCommand::Review(_))))
                {
                    dispatch.admit_explicit(&request).await?;
                } else if !command.admits_operation_at_dispatch()
                    && (dispatch.has_authorization_policies()
                        || request.referenced_resources().next().is_some())
                {
                    dispatch.evaluate_authorization_request(&request).await?;
                }
                let dispatch = dispatch.with_stage_request(request);
                if matches!(command.shell_command(), Some(ShellCommand::Hide(_))) {
                    lineage = lineage.mark_hidden();
                }
                if !disclosure && !count {
                    crate::shell_stream::observe(&lineage);
                }
                if let Some(value) = input.take() {
                    input = Some(value.with_provenance(lineage.clone()));
                }
                if input
                    .as_ref()
                    .and_then(crate::shell_stream::handle)
                    .is_some()
                    && pending.can_queue(command.shell_command())
                {
                    pending.push(
                        command
                            .into_shell_command()
                            .ok_or_else(|| eyre!("expected shell command"))?,
                    );
                    continue;
                }
                let output = Self::invoke_stage_with_global_args(
                    &dispatch,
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
                });
                let mut output = match output {
                    Ok(output) => output,
                    Err(error)
                        if lineage.has_hidden_content()
                            && executor.origin() == ExecutionOrigin::Agent
                            && error
                                .downcast_ref::<crate::agent_chat::ChatBinding>()
                                .is_none() =>
                    {
                        eyre::bail!("Hidden pipeline operation failed");
                    }
                    Err(error) => return Err(error),
                };
                if !disclosure && !count {
                    output = output.with_provenance(lineage);
                }
                let stamped =
                    output
                        .provenance()
                        .clone()
                        .with_source(ProvenanceSource::OperationOutput {
                            operation: stage.operation_name.clone(),
                            tool_call_id: executor.scope_context().tool_call_id.clone(),
                        });
                let output = output.with_provenance(stamped);
                if output.is_failure() {
                    // Keep the failing command's output and deferred error for emission.
                    return Ok(output);
                }
                input = Some(output);
            }
            if let Some(live) = input.as_ref().and_then(crate::shell_stream::handle)
                && !pending.is_empty()
            {
                input = Some(
                    pending
                        .drain(live, executor, variables.read(), true)
                        .await?,
                );
            }
            let mut last =
                input.ok_or_else(|| eyre!("the shell pipeline contained no commands"))?;
            for next in following {
                executor.cancellation().bail_if_cancelled()?;
                drop(last);
                last = next
                    .invoke_statement(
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

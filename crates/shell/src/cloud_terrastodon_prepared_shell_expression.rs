use crate::AgentApprovalPolicy;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::AgentShellStage;
use crate::AgentShellStageEvaluation;
use crate::CallCommand;
use crate::IfCommand;
use crate::ShellCommand;
use crate::ShellInvocationApproval;
use crate::ShellPipelineShape;
use crate::ShellPipelineTrace;
use crate::ShellRuleEngine;
use crate::ShellStageGlobalArgs;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::pipeline_behavior::PipelineBehavior;
use crate::shell_children::ShellChildren;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_list_view::ShellListView;
use crate::shell_pipeline_source::ShellPipelineSource;
use crate::shell_scope_guard::ShellScopeGuard;
use crate::shell_stage_command::ShellStageCommand;
use crate::shell_stage_failure::ShellStageFailure;
use crate::shell_stream::StreamSubscription;
use crate::shell_variable_access::ShellVariableAccess;
use crate::stream_consumption::StreamConsumption;
use crate::stream_pipeline::StreamPipeline;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::ScopedStopAfterGuard;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_cli::NotebookAccountSignIn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ProvenanceSource;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::sync::Arc;
use tracing::Instrument;

/// A shell expression whose execution plan is ready for review.
pub struct CloudTerrastodonPreparedShellExpression {
    pub(crate) execution: ShellExecutionPlan,
    /// Non-executable inspection prefixes, completed resume prefixes or sign-in handoffs.
    pub(crate) metadata: Vec<AgentShellStage>,
    pub(crate) needs_work_cache: bool,
}

impl CloudTerrastodonPreparedShellExpression {
    pub fn is_background(&self) -> bool {
        matches!(
            &self.execution,
            ShellExecutionPlan::Pipeline { commands, .. }
                if commands.iter().any(|call| {
                    matches!(call.shell_command(), Some(ShellCommand::Background(_)))
                })
        )
    }

    /// Return the static pipeline output shape planned for this expression, if known.
    #[must_use]
    pub fn output_shape(&self) -> Option<&ShellPipelineShape> {
        match &self.execution {
            ShellExecutionPlan::Pipeline {
                output_shape,
                following,
                ..
            } => match following.last() {
                Some(last) => last.output_shape(),
                None => output_shape.as_ref(),
            },
            _ => None,
        }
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

    pub fn stages(&self) -> Vec<AgentShellStage> {
        let mut stages = self.metadata.clone();
        if let ShellExecutionPlan::Pipeline {
            commands,
            following,
            ..
        } = &self.execution
        {
            for call in commands {
                stages.push(call.review().clone());
                for child in call.children() {
                    stages.extend(child.stages());
                }
            }
            for next in following {
                stages.extend(next.stages());
            }
        }
        stages
    }
    fn bind_inherited(
        &mut self,
        input: Option<CliOutput>,
        control: &ValueProvenance,
    ) -> Result<()> {
        if let ShellExecutionPlan::Pipeline {
            commands,
            source,
            following,
            ..
        } = &mut self.execution
        {
            if let ShellPipelineSource::Input(slot) = source {
                *slot = input.map(Box::new);
            }
            if control.has_hidden_content() {
                for call in commands {
                    call.inherit_control(control)?;
                }
                for next in following {
                    next.bind_inherited(None, control)?;
                }
            }
        }
        Ok(())
    }

    pub fn approval_evaluations(
        &self,
        policy: &AgentApprovalPolicy,
    ) -> Result<Vec<AgentShellStageEvaluation>> {
        self.stages()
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
        use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
        let context = OperationAuthorizationScopeContext {
            thread_id: thread_id.map(|id| id.to_string()),
            ..Default::default()
        };
        for stage in &self.stages() {
            ShellRuleEngine::check_chat_scope(
                &stage.to_decision_request(ExecutionOrigin::Agent, context.clone()),
                None,
                None,
            )?;
        }
        Ok(())
    }

    pub(crate) fn check_chat_access(
        &self,
        executor: &CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
        profile: Option<&crate::CommandProfileId>,
    ) -> Result<()> {
        // Preparation flattens following statements into stages. Nested branches
        // enter this same check with the caller inherited from their parent.
        for stage in &self.stages() {
            let scoped;
            let caller = if !executor.caller().is_human() {
                executor
            } else if stage.run_as.is_some() {
                scoped = executor
                    .clone()
                    .with_caller(stage.effective_caller(executor));
                &scoped
            } else {
                continue;
            };
            ShellRuleEngine::check_chat_scope(
                &stage.decision_for_executor(caller),
                Some(store),
                profile,
            )?;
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
        self.invoke_with_variables_in(
            executor,
            variables,
            &AgentApprovalStore::for_demo_scope(
                executor.account_scope().map(|scope| scope.account_id()),
            ),
        )
        .await
    }

    /// Evaluate with the same profile store that authorized preparation.
    pub async fn invoke_with_variables_in(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: &ShellVariables,
        rule_store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        self.invoke_in(
            executor,
            rule_store,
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
            if let Some(thread) = thread_id {
                ensure!(
                    executor.caller().chat_id() == Some(thread.to_string().as_str()),
                    "Chat thread does not match the authenticated caller"
                );
            }
            crate::shell_scope_analyzer::ShellScopeAnalyzer::new(variables.read())
                .check_prepared(&self)?;
            let mut guard = ShellScopeGuard::new(variables);
            self.invoke_statement(executor, rule_store, guard.access.reborrow(), reviewer)
                .await
        })
    }
    fn invoke_statement<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        variables: ShellVariableAccess<'a>,
        reviewer: Option<&'a dyn ShellInvocationApproval>,
    ) -> ExecutionFuture<'a, CliOutput> {
        self.invoke_statement_with_pending(executor, rule_store, variables, reviewer, None)
    }

    fn invoke_statement_with_pending<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        variables: ShellVariableAccess<'a>,
        reviewer: Option<&'a dyn ShellInvocationApproval>,
        pending: Option<StreamPipeline>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            // A prepared cell can outlive a catalogue change or a long review.
            if let Some(snapshot) = crate::mod_catalogue::live_catalogue()? {
                for stage in &self.stages() {
                    stage.require_active(&snapshot)?;
                }
            }
            self.check_chat_access(
                executor,
                rule_store,
                variables.read().map(|v| &v.rule_profile),
            )?;
            if executor.origin() == ExecutionOrigin::Agent {
                ensure!(
                    reviewer.is_some()
                        || crate::ShellRunAs::uses_notebook_policy(executor)
                        || !self
                            .stages()
                            .iter()
                            .any(|stage| stage.will_execute && stage.needs_pipeline_input),
                    "agent pipelines with input-bound targets require a reviewer"
                );
            }
            let stream_output = matches!(&self.execution,
                ShellExecutionPlan::Pipeline { commands, following, .. }
                if following.is_empty() && commands.iter().any(|c| c.review().streams_rows)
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
                    .stages()
                    .first()
                    .map(|s| s.command.clone())
                    .unwrap_or_default();
                // The published result belongs to the final stage. Keep the parent
                // executor for earlier stages that precede a caller transition.
                let owner = self
                    .stages()
                    .last()
                    .ok_or_else(|| eyre!("missing stream producer"))?
                    .effective_caller(executor);
                return crate::shell_stream::run(
                    executor,
                    owner,
                    index,
                    name,
                    shape,
                    move |child| {
                        Box::pin(async move {
                            self.execute_stages_with_pending(
                                &child, rule_store, variables, reviewer, pending,
                            )
                            .await
                        })
                    },
                )
                .await;
            }
            self.execute_stages_with_pending(executor, rule_store, variables, reviewer, pending)
                .await
        })
    }

    fn execute_stages<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        variables: ShellVariableAccess<'a>,
        reviewer: Option<&'a dyn ShellInvocationApproval>,
    ) -> ExecutionFuture<'a, CliOutput> {
        self.execute_stages_with_pending(executor, rule_store, variables, reviewer, None)
    }

    fn execute_stages_with_pending<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        mut variables: ShellVariableAccess<'a>,
        reviewer: Option<&'a dyn ShellInvocationApproval>,
        mut pending: Option<StreamPipeline>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let (mut commands, tool_results, source, admit, following) = match self.execution {
                ShellExecutionPlan::AgentAccountSignIn(_) => {
                    eyre::bail!("Agent account sign-in requires the Agent Chat window");
                }
                ShellExecutionPlan::NotebookAccountSignIn(sign_in) => {
                    return Ok(Self::notebook_account_sign_in_output(sign_in));
                }
                ShellExecutionPlan::Pipeline {
                    commands,
                    output_shape: _,
                    tool_results,
                    source,
                    admit,
                    following,
                } => (commands, tool_results, source, admit, following),
            };
            // A producer with downstream operators gets its own history. This
            // keeps raw provider rows out of the final display and lets first
            // release a continuous capture before it completes.
            let split_head = if matches!(source, ShellPipelineSource::ResumeChild(_)) {
                None
            } else {
                commands
                    .iter()
                    .position(|c| c.review().streams_rows)
                    .filter(|&head| {
                        !commands[..head].iter().any(|c| {
                            matches!(
                                c.shell_command(),
                                Some(ShellCommand::Variable(v))
                                    if v.assignment_name().is_some()
                                        || matches!(
                                            v.command,
                                            crate::variable_command::VariableSubcommand::Unset(_)
                                        )
                            )
                        }) && commands[head + 1..].iter().any(|c| {
                            !matches!(
                                c.shell_command(),
                                Some(ShellCommand::Variable(_) | ShellCommand::Background(_))
                            )
                        })
                    })
            };
            if let Some(head) = split_head {
                let shape = commands[head].command().static_source_shape();
                let owner = commands[head].review().effective_caller(executor);
                let name = commands[head].review().command.clone();
                let tail_commands = commands.split_off(head + 1);

                let producer = Self {
                    execution: ShellExecutionPlan::Pipeline {
                        commands,
                        output_shape: shape.clone(),
                        tool_results: tool_results.clone(),
                        source,
                        admit,
                        following: vec![],
                    },
                    metadata: vec![],
                    needs_work_cache: self.needs_work_cache,
                };
                let index = variables
                    .read()
                    .map(|v| v.streams.clone())
                    .unwrap_or_default();
                let producer_workspace = variables.read().map(ShellVariables::stream_view);
                let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
                let start = crate::with_stream_handler(
                    move |value| {
                        let _ = send.send(value.handle());
                    },
                    crate::shell_stream::run(executor, owner, index, name, shape, move |child| {
                        Box::pin(async move {
                            producer
                                .execute_stages_with_pending(
                                    &child,
                                    rule_store,
                                    producer_workspace.as_ref().map_or(
                                        ShellVariableAccess::Unavailable,
                                        ShellVariableAccess::ReadOnly,
                                    ),
                                    reviewer,
                                    pending,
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
                            commands: tail_commands,
                            output_shape: None,
                            tool_results,
                            source: ShellPipelineSource::Input(Some(Box::new(handle))),
                            admit,
                            following,
                        },
                        metadata: vec![],
                        needs_work_cache: self.needs_work_cache,
                    };
                    tail.execute_stages(executor, rule_store, variables, reviewer)
                        .await
                };
                let (producer, consumer) = tokio::join!(start, consume);
                producer?.into_result()?;
                return consumer;
            }
            let mut resume = None;
            let mut input = match source {
                ShellPipelineSource::ResumeChild(index) => {
                    resume = Some(index);
                    None
                }
                ShellPipelineSource::Input(input) => input.map(|value| *value),
                ShellPipelineSource::Inspection(evaluate) => {
                    executor.cancellation().bail_if_cancelled()?;
                    Some(evaluate(executor.cancellation())?)
                }
            };
            let count = commands.len();
            let mut previous_step = None;
            for (ordinal, call) in commands.into_iter().enumerate() {
                let index = call.position() - 1;
                let (mut command, mut stage, children) = call.into_parts();
                let continuation = resume.take();
                let children = match (continuation, children) {
                    (Some(index), ShellChildren::Branch { yes, no, .. }) if index > 0 => {
                        let branch = yes
                            .into_iter()
                            .chain(no)
                            .nth(index - 1)
                            .ok_or_else(|| eyre!("Missing suspended branch"))?;
                        ShellChildren::Block(branch)
                    }
                    (_, children) => children,
                };
                let scoped = stage.scoped_executor(executor, rule_store)?;
                let executor = scoped.as_ref();
                executor.cancellation().bail_if_cancelled()?;
                stage.bind_variables(executor, variables.read(), &command)?;
                command.verify_file_store(rule_store)?;
                let behavior = PipelineBehavior::of(&command, input.is_some());
                let plan = StreamConsumption::plan(
                    behavior,
                    pending
                        .as_ref()
                        .map(StreamPipeline::state)
                        .unwrap_or_default(),
                    ordinal + 1 == count,
                );
                if let Some(value) = &input {
                    stage.bind_metadata(executor, value, plan)?;
                }
                let consumption = input
                    .as_ref()
                    .and_then(crate::shell_stream::handle)
                    .map(|_| plan);
                if consumption == Some(StreamConsumption::Bind) {
                    // The consumer cannot be authorized until it has concrete arguments.
                    // Admit the read independently before binding or invoking provider code.
                    let live = input
                        .as_ref()
                        .and_then(crate::shell_stream::handle)
                        .ok_or_else(|| eyre!("Missing producer for bound input"))?;
                    let request = crate::stream_read::StreamRead::request(&stage, executor)?;
                    let subscription = StreamSubscription::admit(live, executor, &request).await?;
                    let rows = StreamPipeline::for_consumer(pending.take(), subscription)
                        .materialize(executor, &mut variables, false, rule_store)
                        .await?
                        .with_provenance(stage.lineage());
                    executor.cancellation().bail_if_cancelled()?;
                    stage.bind_metadata(executor, &rows, plan)?;
                    input = Some(rows);
                }
                let mut stage = if stage.needs_pipeline_input {
                    let value = input.take().ok_or_else(|| {
                        eyre!(
                            "shell stage {} (`{}`) requires pipeline input",
                            index + 1,
                            stage.command
                        )
                    })?;
                    let mut bound = command
                        .bind_pipeline_input(&value, stage.clone())
                        .wrap_err_with(|| {
                            format!("Binding shell stage {} (`{}`)", index + 1, stage.command)
                        })?;
                    command
                        .prepare_stage(&mut bound, executor, tool_results.as_ref(), rule_store)
                        .await?;
                    if let Some(admit) = admit {
                        admit(&bound)?;
                    }
                    if let Some(reviewer) = reviewer {
                        reviewer.approve(&bound, &value, executor).await?;
                        executor.cancellation().bail_if_cancelled()?;
                    } else if executor.origin() == ExecutionOrigin::Agent {
                        ensure!(
                            executor.has_agent_profile(),
                            "agent pipeline input requires review"
                        );
                    }
                    if bound.is_call() {
                        input = Some(value);
                    }
                    bound
                } else {
                    stage
                };
                if let Some(ShellCommand::Call(call)) = command.shell_command() {
                    let receiver = input
                        .as_ref()
                        .ok_or_else(|| eyre!("Missing method receiver"))?;
                    let actual = call.resolve(receiver)?;
                    ensure!(
                        stage.invocation_plan.as_ref()
                            == Some(&CallCommand::invocation_plan(actual)),
                        "The receiver for call {:?} changed after review. Review the invocation again.",
                        call.name,
                    );
                }
                let invocation_executor = stage
                    .invocation_plan
                    .clone()
                    .map(|plan| executor.with_approved_invocation(plan))
                    .transpose()?;
                let stage_executor = match reviewer {
                    Some(reviewer)
                        if continuation.is_none()
                            && executor.origin() == ExecutionOrigin::Agent =>
                    {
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
                if stage.deferred_preparation {
                    command.prepare_approved(&mut stage, dispatch).await?;
                }
                let request = stage.decision_for_executor(dispatch);
                let behavior = PipelineBehavior::of(&command, input.is_some());
                let disclosure = behavior == PipelineBehavior::Disclose;
                let count = behavior == PipelineBehavior::Count;
                let mut lineage = behavior.provenance(stage.lineage());
                let mut timeout = None;
                let mut admitted = None;
                let mut stream_input = None;
                if matches!(
                    consumption,
                    Some(StreamConsumption::Queue | StreamConsumption::Drain)
                ) {
                    let value = input.take().ok_or_else(|| eyre!("Missing stream input"))?;
                    let live = crate::shell_stream::handle(&value)
                        .ok_or_else(|| eyre!("Expected live stream input"))?;
                    let subscription = StreamSubscription::admit(live, dispatch, &request).await?;
                    if consumption == Some(StreamConsumption::Queue) {
                        let mut pipeline =
                            StreamPipeline::for_consumer(pending.take(), subscription);
                        pipeline.push(command, dispatch.clone())?;
                        pending = Some(pipeline);
                        crate::shell_stream::observe(&lineage);
                        previous_step =
                            ShellPipelineTrace::record(&stage.command, previous_step, &value, None);
                        input = Some(value.with_provenance(lineage));
                        continue;
                    }
                    let publish = matches!(
                        command.shell_command(),
                        Some(ShellCommand::Background(_) | ShellCommand::Variable(_))
                    );
                    let rows = if count && pending.is_none() {
                        subscription.count_input(dispatch).await?
                    } else {
                        StreamPipeline::for_consumer(pending.take(), subscription)
                            .materialize(dispatch, &mut variables, publish, rule_store)
                            .await?
                    };
                    dispatch.cancellation().bail_if_cancelled()?;
                    lineage = lineage.join(rows.provenance());
                    // Branches inherit the same source even after a lazy transformation.
                    input = Some(
                        if behavior == PipelineBehavior::Branch
                            && rows.historical_receipt().is_none()
                        {
                            rows.with_source_receipt(&value)?
                        } else {
                            rows
                        },
                    );
                } else if consumption == Some(StreamConsumption::StreamInput) {
                    let value = input.take().ok_or_else(|| eyre!("Missing stream input"))?;
                    let live = crate::shell_stream::handle(&value)
                        .ok_or_else(|| eyre!("Expected live stream input"))?;
                    let read_request = crate::stream_read::StreamRead::request(&stage, dispatch)?;
                    let subscription =
                        StreamSubscription::admit(live, dispatch, &read_request).await?;
                    stream_input = Some(StreamPipeline::for_consumer(pending.take(), subscription));
                } else if consumption == Some(StreamConsumption::Finish) {
                    let source = input
                        .as_ref()
                        .and_then(crate::shell_stream::handle)
                        .ok_or_else(|| eyre!("Missing pending stream"))?;
                    let subscription =
                        StreamSubscription::admit(source, dispatch, &request).await?;
                    pending = Some(StreamPipeline::for_consumer(pending.take(), subscription));
                } else if matches!(
                    behavior,
                    PipelineBehavior::FileRead | PipelineBehavior::FileWrite { .. }
                ) {
                    let (child, deadline) = dispatch.admit_stage(request.clone()).await?;
                    timeout = deadline;
                    admitted = Some(child);
                } else if continuation.is_none() && !command.admits_operation_at_dispatch() {
                    timeout =
                        crate::pipeline_authorization::admit_direct(dispatch, &request).await?;
                }
                if let PipelineBehavior::Forward(action) = behavior {
                    input = action.apply(input, lineage, &mut variables, pending.as_mut())?;
                    if let Some(value) = &input {
                        crate::shell_stream::observe(value.provenance());
                        previous_step =
                            ShellPipelineTrace::record(&stage.command, previous_step, value, None);
                    }
                    continue;
                }
                // The reviewer's profile admitted this control-flow stage. Its
                // children each obtain their own freshly evaluated profile, on
                // top of the same host restrictions and cancellation scope.
                let dispatch = if reviewer.is_some()
                    && matches!(
                        children,
                        ShellChildren::Block(_) | ShellChildren::Branch { .. }
                    ) {
                    executor.with_stage_request(request)
                } else {
                    admitted.unwrap_or_else(|| dispatch.with_stage_request(request))
                };
                if !disclosure && !count {
                    crate::shell_stream::observe(&lineage);
                }
                if let Some(value) = input.take() {
                    input = Some(value.with_provenance(lineage.clone()));
                }
                // Mapping a list preserves its outer cardinality. Extracting a list
                // from a scalar record or a Result exposes a new, inner length.
                let scalar_projection = matches!(
                    behavior,
                    PipelineBehavior::MapRows | PipelineBehavior::Project(_)
                ) && input
                    .as_ref()
                    .and_then(CliOutput::peek_facet_rows)
                    .is_some_and(|value| ShellListView::new(value).is_none());
                let store_name = if behavior == PipelineBehavior::Replace
                    && let Some(ShellCommand::Variable(var)) = command.shell_command()
                {
                    var.assignment_name().map(str::to_owned)
                } else {
                    None
                };
                let block_pending = if matches!(children, ShellChildren::Block(_)) {
                    pending.take()
                } else {
                    None
                };
                // Prepared calls split off branch and block plans. The row program
                // stays on the leaf command for materialized or streaming execution.
                let trace_rows = previous_step.is_some()
                    && matches!(children, ShellChildren::Leaf)
                    && matches!(command.children()?, ShellChildren::Rows { .. });
                let invoke = async |child: CloudTerrastodonExecutor| {
                    match children {
                        ShellChildren::Block(mut body) => {
                            let control = stage
                                .argument_provenance
                                .get("condition")
                                .cloned()
                                .unwrap_or_default();
                            body.bind_inherited(input, &control)?;
                            return body
                                .invoke_statement_with_pending(
                                    &child,
                                    rule_store,
                                    variables.reborrow(),
                                    reviewer,
                                    block_pending,
                                )
                                .await;
                        }
                        ShellChildren::Branch {
                            mut condition,
                            yes,
                            no,
                        } => {
                            condition.bind_inherited(
                                input.as_ref().map(CliOutput::clone_value),
                                &ValueProvenance::new(),
                            )?;
                            let predicate = condition
                                .invoke_statement(
                                    &child,
                                    rule_store,
                                    variables.reborrow(),
                                    reviewer,
                                )
                                .await;
                            // Both the condition and its chosen branch receive
                            // the original operand. A suspended leaf saves its
                            // own binding only. Never replay the producer or
                            // substitute an empty operand after approval.
                            let predicate = match predicate {
                                Err(error)
                                    if input.is_some()
                                        && error.is::<crate::agent_chat::ChatBinding>() =>
                                {
                                    eyre::bail!(
                                        "Cannot suspend an if condition with pending pipeline input. {error:#}"
                                    );
                                }
                                result => result?,
                            };
                            let chosen = if IfCommand::is_truthy(&predicate)? {
                                yes
                            } else {
                                no
                            };
                            let mut control = predicate.provenance().clone();
                            if control.has_hidden_content() {
                                control = control.mark_hidden().mark_predicate_tainted();
                            }
                            let output = if let Some(mut branch) = chosen {
                                branch.bind_inherited(input, &control)?;
                                branch
                                    .invoke_statement(
                                        &child,
                                        rule_store,
                                        variables.reborrow(),
                                        reviewer,
                                    )
                                    .await?
                            } else {
                                input.unwrap_or_else(CliOutput::none)
                            };
                            return Ok(output.with_provenance(control));
                        }
                        _ => {}
                    }
                    command.check_logging(stage.lineage().has_hidden_content())?;

                    Self::invoke_stage_with_global_args(
                        &child,
                        &stage.command,
                        &stage.global_args,
                        command,
                        input,
                        stream_input,
                        tool_results.as_ref(),
                        rule_store,
                        &mut variables,
                    )
                    .await
                };
                // A row can execute another complete pipeline. Box the dispatch
                // before tracing to keep recursive debug poll frames small on Windows.
                let invocation: ExecutionFuture<'_, CliOutput> = if let Some(limit) = timeout {
                    Box::pin(dispatch.with_execution_timeout(limit, stage.command.clone(), invoke))
                } else {
                    Box::pin(invoke(dispatch))
                };
                let (output, input_rows) = if trace_rows {
                    ShellPipelineTrace::capture_rows(invocation).await
                } else {
                    (invocation.await, None)
                };
                let output = output.map_err(|error| {
                    ShellStageFailure::wrap(error, index + 1, &stage.command, &lineage)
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
                    if scalar_projection
                        && output.provenance().has_hidden_content()
                        && output
                            .peek_facet_rows()
                            .and_then(ShellListView::new)
                            .is_some()
                    {
                        let restricted = output
                            .provenance()
                            .clone()
                            .mark_hidden()
                            .mark_predicate_tainted();
                        output = output.with_provenance(restricted);
                    }
                }
                if let Some(name) = store_name
                    && let Some(vars) = variables.write()
                {
                    vars.set(&name, output.clone_value())?;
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
                previous_step =
                    ShellPipelineTrace::record(&stage.command, previous_step, &output, input_rows);
                if output.is_failure() {
                    // A deferred failure can be separated from the value by the
                    // notebook renderer. Retain restrictions on the report too.
                    if output.provenance().has_hidden_content() {
                        let provenance = output.provenance().clone();
                        return Ok(output.map_failure(|error| {
                            ShellStageFailure::wrap(error, index + 1, &stage.command, &provenance)
                        }));
                    }
                    return Ok(output);
                }
                input = Some(output);
            }
            if let Some(pipeline) = pending {
                input = Some(
                    pipeline
                        .materialize(executor, &mut variables, true, rule_store)
                        .await?,
                );
            }
            let mut last =
                input.ok_or_else(|| eyre!("the shell pipeline contained no commands"))?;
            for next in following {
                executor.cancellation().bail_if_cancelled()?;
                drop(last);
                last = next
                    .invoke_statement(executor, rule_store, variables.reborrow(), reviewer)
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
        reason = "Stage execution passes the explicit executor, command, cancellation bounds, input, stream input, and workspace handles."
    )]
    async fn invoke_stage_with_global_args(
        executor: &CloudTerrastodonExecutor,
        stage_command: &str,
        global_args: &ShellStageGlobalArgs,
        command: ShellStageCommand,
        input: Option<CliOutput>,
        stream_input: Option<StreamPipeline>,
        tool_results: Option<&ShellToolResults>,
        rule_store: &AgentApprovalStore,
        variables: &mut ShellVariableAccess<'_>,
    ) -> Result<CliOutput> {
        let stop_after_duration = global_args.parsed_duration()?;
        let stop_after_pattern = global_args.stop_after.as_deref();
        if stop_after_duration.is_none() && stop_after_pattern.is_none() {
            return command
                .invoke(
                    executor,
                    input,
                    stream_input,
                    tool_results,
                    rule_store,
                    variables,
                )
                .await;
        }
        let run_with_span_stop = move |stage_executor: CloudTerrastodonExecutor| async move {
            let Some(pattern) = stop_after_pattern else {
                let output = command
                    .invoke(
                        &stage_executor,
                        input,
                        stream_input,
                        tool_results,
                        rule_store,
                        variables,
                    )
                    .await?;
                stage_executor.cancellation().bail_if_cancelled()?;
                return eyre::Ok(output);
            };
            let (token, work) = stage_executor.cancellable_child_scope(move |child| async move {
                let output = command
                    .invoke(
                        &child,
                        input,
                        stream_input,
                        tool_results,
                        rule_store,
                        variables,
                    )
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

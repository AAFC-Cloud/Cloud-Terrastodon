use crate::AgentApprovalStore;
use crate::AgentShellStage;
use crate::CloudTerrastodonPreparedShellExpression as Plan;
use crate::CloudTerrastodonShellContext;
use crate::CloudTerrastodonShellExpression as Expression;
use crate::ShellCommand;
use crate::ShellRunAs;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::pipeline_behavior::PipelineBehavior;
use crate::pipeline_rewrite::PipelineRewrite;
use crate::planned_pipeline::PlannedPipeline;
use crate::shell_children::ShellChildren;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_stage_command::ShellStageCommand;
use crate::stream_consumption::StreamConsumption;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::FieldProvenancePath;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;

/// The executable leaf owns its review. A detached, editable projection
/// (for example one restored from history) can never replace it.
pub(crate) struct PreparedShellCall {
    command: ShellStageCommand,
    review: AgentShellStage,
    position: usize,
    children: ShellChildren<Plan>,
}

impl PreparedShellCall {
    pub(crate) fn lower(
        parsed: ShellPipelineStage,
        caller: Option<ShellRunAs>,
        plan: &PlannedPipeline,
    ) -> Result<Self> {
        let mut review = parsed.review(caller, Some(plan))?;
        review.begin_attempt();
        let position = parsed.position;
        let mut command = parsed.into_args();
        if let Some(PipelineRewrite::Test {
            position: test,
            stages,
        }) = &plan.rewrite
            && *test == position
            && let ShellStageCommand::Shell(_, _, children) = &mut command
        {
            *children = Box::new(ShellChildren::Test(stages.clone())).into();
        }
        Ok(Self {
            position,
            command,
            review,
            children: ShellChildren::Leaf,
        })
    }

    pub(crate) fn position(&self) -> usize {
        self.position
    }
    pub(crate) fn review(&self) -> &AgentShellStage {
        &self.review
    }
    pub(crate) fn command(&self) -> &ShellStageCommand {
        &self.command
    }
    pub(crate) fn shell_command(&self) -> Option<&ShellCommand> {
        self.command.shell_command()
    }

    pub(crate) fn children(&self) -> impl Iterator<Item = &Plan> {
        self.children.expressions()
    }
    pub(crate) fn children_mut(&mut self) -> impl Iterator<Item = &mut Plan> {
        self.children.expressions_mut()
    }
    fn visit_mut(&mut self, f: &mut impl FnMut(&mut AgentShellStage) -> Result<()>) -> Result<()> {
        f(&mut self.review)?;
        for child in self.children.expressions_mut() {
            child.visit_mut(f)?;
        }
        Ok(())
    }
    fn join_control(stage: &mut AgentShellStage, control: &ValueProvenance) -> Result<()> {
        let entry = stage
            .argument_provenance
            .entry(FieldProvenancePath::parse("condition")?)
            .or_default();
        *entry = entry.join(control);
        Ok(())
    }
    pub(crate) fn restore_control(&mut self, control: &ValueProvenance) -> Result<()> {
        Self::join_control(&mut self.review, control)
    }
    pub(crate) fn inherit_control(&mut self, control: &ValueProvenance) -> Result<()> {
        self.visit_mut(&mut |stage| Self::join_control(stage, control))
    }
    fn take_children(&mut self, read_only: bool) -> Result<ShellChildren<Expression>> {
        // Rows execute later, possibly from a stream. Keep the enclosing
        // admission mode with the program when binding concrete row inputs.
        if let ShellStageCommand::Shell(_, _, cell) = &mut self.command
            && let Some(ShellChildren::Rows {
                read_only: mode, ..
            }) = cell.get_mut().map(Box::as_mut)
        {
            *mode = read_only;
        }
        if let ShellStageCommand::Shell(_, _, cell) = &mut self.command
            && matches!(
                cell.get().map(Box::as_ref),
                Some(ShellChildren::Branch { .. } | ShellChildren::Block(_))
            )
        {
            return Ok(*cell
                .take()
                .ok_or_else(|| eyre::eyre!("Missing child expression"))?);
        }
        Ok(ShellChildren::Leaf)
    }
    pub(crate) fn into_parts(self) -> (ShellStageCommand, AgentShellStage, ShellChildren<Plan>) {
        (self.command, self.review, self.children)
    }

    pub(crate) async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        input: Option<&CliOutput>,
        tool_results: Option<&ShellToolResults>,
        rule_store: &AgentApprovalStore,
    ) -> Result<bool> {
        let stage = &mut self.review;
        let scoped = stage.scoped_executor(executor, rule_store)?;
        let executor = scoped.as_ref();
        stage.bind_variables(executor, variables, &self.command)?;
        if variables.is_some()
            && let Some(query) = self.command.stream_query()
        {
            stage.resources = query.resolve(variables)?.resources(executor)?;
        }
        if let Some(value) = input {
            stage.bind_metadata(
                executor,
                value,
                StreamConsumption::plan(
                    PipelineBehavior::of(&self.command, true),
                    Default::default(),
                    false,
                ),
            )?;
        }
        if stage.needs_pipeline_input {
            stage
                .notes
                .push("Approval uses the concrete arguments bound from pipeline input.".to_owned());
            return Ok(false);
        }
        self.command
            .prepare_stage(stage, executor, tool_results, rule_store)
            .await
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Each child inherits the same workspace, policy and shell admission constraints"
    )]
    pub(crate) async fn prepare_children(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        results: Option<&ShellToolResults>,
        variables: Option<&ShellVariables>,
        admit: Option<fn(&AgentShellStage) -> Result<()>>,
        context: &CloudTerrastodonShellContext,
        present: bool,
        rule_store: &AgentApprovalStore,
    ) -> Result<bool> {
        let caller = match self.shell_command() {
            Some(ShellCommand::RunAs(args)) => Some(args.identity),
            _ => self.review.run_as,
        };
        let prepare = async |expr: Box<Expression>| {
            let plan = expr
                .prepare_statement(
                    executor,
                    results,
                    variables,
                    admit,
                    context.clone(),
                    caller,
                    present,
                    rule_store,
                )
                .await?;
            ensure!(
                plan.agent_account_sign_in().is_none(),
                "Sign-in must be standalone"
            );
            eyre::Ok(Box::new(plan))
        };
        self.children = match self.take_children(admit.is_some())? {
            ShellChildren::Block(body) => ShellChildren::Block(prepare(body).await?),
            ShellChildren::Branch { condition, yes, no } => ShellChildren::Branch {
                condition: prepare(condition).await?,
                yes: match yes {
                    Some(b) => Some(prepare(b).await?),
                    None => None,
                },
                no: match no {
                    Some(b) => Some(prepare(b).await?),
                    None => None,
                },
            },
            _ => ShellChildren::Leaf,
        };
        Ok(self.children().any(Plan::needs_work_cache))
    }
    pub(crate) async fn resume(
        &mut self,
        encoded: Option<&str>,
        saved: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
        results: &ShellToolResults,
        rule_store: &AgentApprovalStore,
    ) -> Result<Option<CliOutput>> {
        ensure!(
            self.review.needs_pipeline_input
                && self.review.attempt_id.is_some()
                && self.review.attempt_id == saved.attempt_id
                && saved.command == self.review.command
                && saved.operation_name == self.review.operation_name
                && saved.run_as == self.review.run_as
                && saved.global_args == self.review.global_args,
            "Invocation changed during review"
        );
        let mut original = self.review.clone();
        let input = if original.is_call() {
            let attempt = original
                .attempt_id
                .ok_or_else(|| eyre::eyre!("Missing method attempt"))?;
            let input = results.paused_receiver(attempt)?;
            original.bind_metadata(executor, &input, StreamConsumption::Bind)?;
            input
        } else {
            let encoded = encoded
                .ok_or_else(|| eyre::eyre!("A legacy pending binding requires fresh review"))?;
            let input = self.command.restore_operand(encoded)?;
            original.pipeline_input = saved.pipeline_input.clone();
            match &saved.pipeline_input {
                Some(p) => input.with_provenance(p.provenance.clone()),
                None => input,
            }
        };
        let mut bound = self.command.bind_pipeline_input(&input, original)?;
        let scoped = bound.scoped_executor(executor, rule_store)?;
        self.command
            .prepare_stage(&mut bound, &scoped, Some(results), rule_store)
            .await?;
        ensure!(
            bound.canonical_arguments == saved.canonical_arguments
                && bound.resolved_scope == saved.resolved_scope
                && bound.pipeline_input == saved.pipeline_input
                && bound.argument_provenance == saved.argument_provenance
                && bound.resources == saved.resources
                && bound.subspace_snapshot() == saved.subspace_snapshot(),
            "Binding changed during review"
        );
        self.review = bound;
        Ok(self.review.is_call().then_some(input))
    }
}

impl Plan {
    fn visit_mut(&mut self, f: &mut impl FnMut(&mut AgentShellStage) -> Result<()>) -> Result<()> {
        for stage in &mut self.metadata {
            f(stage)?;
        }
        if let crate::shell_execution_plan::ShellExecutionPlan::Pipeline {
            commands,
            following,
            ..
        } = &mut self.execution
        {
            for call in commands {
                call.visit_mut(f)?;
            }
            for next in following {
                next.visit_mut(f)?;
            }
        }
        Ok(())
    }
    pub(crate) fn restore_attempts<'a>(
        &mut self,
        mut saved: impl Iterator<Item = &'a AgentShellStage>,
    ) -> Result<()> {
        self.visit_mut(&mut |stage| {
            let original = saved
                .next()
                .ok_or_else(|| eyre::eyre!("Missing reviewed stage"))?;
            ensure!(
                stage.command == original.command
                    && stage.operation_name == original.operation_name
                    && stage.run_as == original.run_as,
                "Review stage changed"
            );
            stage.attempt_id = original.attempt_id;
            Ok(())
        })?;
        ensure!(
            saved.next().is_none(),
            "Unexpected additional review stages"
        );
        Ok(())
    }
}

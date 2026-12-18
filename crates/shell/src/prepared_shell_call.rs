use crate::AgentShellStage;
use crate::ShellCommand;
use crate::ShellRunAs;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::pipeline_behavior::PipelineBehavior;
use crate::pipeline_rewrite::PipelineRewrite;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_stage_command::ShellStageCommand;
use crate::stream_consumption::StreamConsumption;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;

/// The executable leaf owns its review. A detached, editable projection
/// (for example one restored from history) can never replace it.
pub(crate) struct PreparedShellCall {
    command: ShellStageCommand,
    review: AgentShellStage,
    position: usize,
}

impl PreparedShellCall {
    pub(crate) fn lower(
        parsed: ShellPipelineStage,
        caller: &mut Option<ShellRunAs>,
        rewrite: Option<&PipelineRewrite>,
    ) -> Result<Self> {
        let mut review = parsed.review(caller, rewrite)?;
        review.begin_attempt();
        Ok(Self {
            command: parsed.args,
            review,
            position: parsed.position,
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

    pub(crate) fn into_parts(self) -> (ShellStageCommand, AgentShellStage) {
        (self.command, self.review)
    }

    pub(crate) async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        input: Option<&CliOutput>,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<bool> {
        let stage = &mut self.review;
        let scoped = stage.scoped_executor(executor)?;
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
            .prepare_stage(stage, executor, tool_results)
            .await
    }

    pub(crate) async fn resume(
        &mut self,
        encoded: &str,
        saved: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
        results: &ShellToolResults,
    ) -> Result<()> {
        ensure!(
            self.review.needs_pipeline_input
                && saved.command == self.review.command
                && saved.operation_name == self.review.operation_name
                && saved.run_as == self.review.run_as
                && saved.global_args == self.review.global_args,
            "Invocation changed during review"
        );
        let input = self.command.restore_operand(encoded)?;
        let mut original = self.review.clone();
        original.pipeline_input = saved.pipeline_input.clone();
        let mut bound = self.command.bind_pipeline_input(&input, original)?;
        let scoped = bound.scoped_executor(executor)?;
        self.command
            .prepare_stage(&mut bound, &scoped, Some(results))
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
        Ok(())
    }
}

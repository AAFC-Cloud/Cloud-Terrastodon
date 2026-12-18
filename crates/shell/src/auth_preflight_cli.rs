use crate::AgentShellStage;
use crate::AuthPreflightReport;
use crate::AuthPreflightStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShellCommand;
use crate::ShellVariables;
use crate::pipeline_behavior::PipelineBehavior;
use crate::preflight_input::PreflightInput;
use crate::shell_children::ShellChildren;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_stage_command::ShellStageCommand;
use crate::stream_consumption::StreamConsumption;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
#[derive(Facet)]
pub struct AuthPreflightArgs {
    /// Shell expression to inspect.
    #[facet(figue::positional)]
    pub expression: String,
}
impl AuthPreflightArgs {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        let mut stages = Vec::new();
        let expression = self.expression.parse()?;
        crate::shell_scope_analyzer::ShellScopeAnalyzer::new(variables).analyze(&expression)?;
        Self::inspect(
            &expression,
            executor,
            variables,
            PreflightInput::default(),
            "",
            &mut stages,
        )
        .await?;
        Ok(CliOutput::facet(AuthPreflightReport { stages }))
    }

    async fn inspect(
        expression: &CloudTerrastodonShellExpression,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        mut inherited: PreflightInput,
        path: &str,
        stages: &mut Vec<AuthPreflightStage>,
    ) -> Result<PreflightInput> {
        let mut result = PreflightInput::default();
        for statement in std::iter::once(expression).chain(&expression.following_statements) {
            result = std::mem::take(&mut inherited);
            let rewrite = statement.preview_rewrite(result.present(), variables)?;
            let mut caller = None;
            for (index, command) in statement.commands.iter().enumerate() {
                let stage = command.review(&mut caller, rewrite.as_ref())?;
                if !stage.will_execute {
                    continue;
                }
                let scoped = stage.scoped_executor(executor)?;
                result = Box::pin(Self::command(
                    &command.args,
                    stage,
                    &scoped,
                    variables,
                    result,
                    index + 1 == statement.commands.len(),
                    path,
                    stages,
                ))
                .await?;
            }
        }
        Ok(result)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Admission needs the terminal position of each nested stage"
    )]
    async fn command(
        command: &ShellStageCommand,
        mut stage: AgentShellStage,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        prior: PreflightInput,
        last: bool,
        path: &str,
        stages: &mut Vec<AuthPreflightStage>,
    ) -> Result<PreflightInput> {
        stage.bind_variables(executor, variables, command)?;
        let behavior = PipelineBehavior::of(command, prior.present());
        let consumption = prior.bind(&mut stage, behavior, last)?;
        if consumption == Some(StreamConsumption::Bind) {
            let read = crate::stream_read::StreamRead::request(&stage, executor)?;
            stages.push(
                AuthPreflightStage::preview(executor, "stream read", read, false, false, path)
                    .await,
            );
        }
        if !stage.needs_pipeline_input {
            command.canonicalize_arguments(&mut stage, executor).await?;
            if let Some(ShellCommand::Open(open)) = command.shell_command() {
                stage.resources.push(
                    crate::file_open_target::FileOpenTarget::pin(&open.path, open.mode)?
                        .descriptor()?,
                );
            }
        }
        if let Some(query) = command.stream_query() {
            stage
                .resources
                .extend(query.resolve(variables)?.resources(executor)?);
        }
        Self::report(
            &stage,
            executor,
            stage.needs_pipeline_input || consumption == Some(StreamConsumption::Bind),
            path,
            stages,
        )
        .await?;
        if let PipelineBehavior::Forward(action) = behavior {
            return Ok(prior.forwarded(action));
        }
        if let PipelineBehavior::Load(name) = behavior
            && let Some(value) = variables.and_then(|vars| vars.get(name))
        {
            return PreflightInput::value(value);
        }
        let children = command.children()?;
        if let ShellChildren::Branch { condition, yes, no } = children {
            let mut outputs = PreflightInput::default();
            let predicate = Self::inspect(
                condition,
                executor,
                variables,
                prior.clone(),
                &format!("{path}if condition / "),
                stages,
            )
            .await?;
            for (label, branch) in [("then", yes.as_ref()), ("else", no.as_ref())] {
                let result = if let Some(branch) = branch {
                    let path = format!("{path}if {label} / ");
                    Self::inspect(branch, executor, variables, prior.clone(), &path, stages).await?
                } else {
                    prior.clone()
                };
                outputs.join(result);
            }
            outputs.under_condition(&predicate);
            return Ok(outputs);
        }
        let rows = children.pipelines();
        if !rows.is_empty() {
            let child = format!("{path}{} row / ", stage.command);
            Box::pin(Self::rows(rows, executor, variables, &child, stages)).await?;
        }
        if consumption == Some(StreamConsumption::Queue) {
            return Ok(prior.queued(&stage, behavior));
        }
        PreflightInput::result(&stage, behavior)
    }

    async fn report(
        stage: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
        deferred: bool,
        path: &str,
        stages: &mut Vec<AuthPreflightStage>,
    ) -> Result<()> {
        let ask = stage
            .built_in()?
            .is_some_and(|cmd| cmd.registration.ask_by_default);
        stages.push(
            AuthPreflightStage::preview(
                executor,
                &stage.command,
                stage.decision_for_executor(executor),
                ask,
                deferred,
                path,
            )
            .await,
        );
        Ok(())
    }

    async fn rows(
        pipelines: &[Vec<ShellReviewStep>],
        parent: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        path: &str,
        stages: &mut Vec<AuthPreflightStage>,
    ) -> Result<()> {
        for pipeline in pipelines {
            let mut scoped = None;
            let mut prior = PreflightInput::default();
            for (index, step) in pipeline.iter().enumerate() {
                let executor = scoped.as_ref().unwrap_or(parent);
                match step {
                    ShellReviewStep::Concrete(command) => {
                        let mut stage = command.approval()?.clone();
                        stage.needs_pipeline_input = command.args.needs_pipeline_input();
                        prior = Self::command(
                            &command.args,
                            stage,
                            executor,
                            variables,
                            prior,
                            index + 1 == pipeline.len(),
                            path,
                            stages,
                        )
                        .await?;
                        if let Some(ShellCommand::RunAs(args)) = command.args.shell_command()
                            && executor.caller().is_human()
                        {
                            scoped = Some(args.identity.scoped(executor)?);
                        }
                    }
                    ShellReviewStep::Switch(identity, stage) => {
                        Self::report(stage, executor, false, path, stages).await?;
                        if executor.caller().is_human() {
                            scoped = Some(identity.scoped(executor)?);
                        }
                    }
                    ShellReviewStep::Row(stage, nested) => {
                        Self::report(stage, executor, false, path, stages).await?;
                        let child = format!("{path}{} row / ", stage.command);
                        Box::pin(Self::rows(nested, executor, variables, &child, stages)).await?;
                        prior = PreflightInput::result(stage, PipelineBehavior::Invoke)?;
                    }
                    ShellReviewStep::Deferred(command) => {
                        let stage = command.stage(
                            command.name.clone(),
                            Default::default(),
                            None,
                            None,
                            None,
                        );
                        Self::report(&stage, executor, true, path, stages).await?;
                        prior = PreflightInput::result(&stage, PipelineBehavior::Invoke)?;
                    }
                    ShellReviewStep::Provider(operation) => {
                        stages.push(AuthPreflightStage {
                            command: operation.clone(),
                            operation: operation.clone(),
                            reason: format!("{path}Provider input will be checked when bound"),
                            decision: "Deferred".into(),
                            resources: vec![],
                            has_hidden_inputs: false,
                        });
                        prior = PreflightInput::value(&CliOutput::none())?;
                    }
                }
            }
        }
        Ok(())
    }
}
cloud_terrastodon_registry::register_thing!(AuthPreflightArgs);
cloud_terrastodon_registry::register_agent_command!(AuthPreflightArgs, ask_by_default: false, effects = []);

use crate::AgentApprovalStore;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::SafetyPreflightReport;
use crate::SafetyPreflightStage;
use crate::ShellCommand;
use crate::ShellVariables;
use crate::pipeline_behavior::PipelineBehavior;
use crate::preflight_input::PreflightInput;
use crate::scope_command::ScopeSubcommand;
use crate::shell_children::ShellChildren;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_stage_command::ShellStageCommand;
use crate::stream_consumption::StreamConsumption;
use crate::variable_command::VariableSubcommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;

type Bindings = Vec<BTreeMap<String, Option<PreflightInput>>>;

/// Inspect the execution plan without running the quoted expression.
#[derive(Debug, Facet)]
pub struct SafetyPreflightArgs {
    /// Shell expression to inspect.
    #[facet(figue::positional)]
    pub expression: String,
}
impl SafetyPreflightArgs {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: &AgentApprovalStore,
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
            &mut vec![BTreeMap::new()],
            rule_store,
        )
        .await?;
        Ok(CliOutput::facet(SafetyPreflightReport { stages }))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Preflight carries the active policy and workspace through each nested pipeline"
    )]
    async fn inspect(
        expression: &CloudTerrastodonShellExpression,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        mut inherited: PreflightInput,
        path: &str,
        stages: &mut Vec<SafetyPreflightStage>,
        bindings: &mut Bindings,
        rule_store: &AgentApprovalStore,
    ) -> Result<PreflightInput> {
        let mut result = PreflightInput::default();
        for statement in std::iter::once(expression).chain(&expression.following_statements) {
            result = std::mem::take(&mut inherited);
            let plan = statement.preview_plan(result.present(), variables)?;

            for (index, command) in statement.commands.iter().enumerate() {
                let stage = command.review(None, Some(&plan))?;
                if !stage.will_execute {
                    continue;
                }
                let scoped = stage.scoped_executor(executor, rule_store)?;
                result = Box::pin(Self::command(
                    command.args(),
                    plan.rows_at(command.position),
                    stage,
                    &scoped,
                    variables,
                    result,
                    index + 1 == statement.commands.len(),
                    path,
                    stages,
                    bindings,
                    rule_store,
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
        planned_rows: Option<&[Vec<ShellReviewStep>]>,
        mut stage: AgentShellStage,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        prior: PreflightInput,
        last: bool,
        path: &str,
        stages: &mut Vec<SafetyPreflightStage>,
        bindings: &mut Bindings,
        rule_store: &AgentApprovalStore,
    ) -> Result<PreflightInput> {
        let mut loaded = None;
        for (field, name) in command.variable_reads() {
            match bindings
                .iter()
                .rev()
                .find_map(|scope| scope.get(name.trim()))
            {
                Some(Some(value)) => {
                    value.bind_variable(&mut stage, field)?;
                    loaded = Some(value.clone());
                }
                Some(None) => {
                    eyre::bail!("Variable is unset");
                }
                None => stage.bind_variables(executor, variables, command)?,
            }
        }
        let behavior = PipelineBehavior::of(command, prior.present());
        let consumption = prior.bind(&mut stage, behavior, last)?;
        if consumption == Some(StreamConsumption::Bind) {
            let read = crate::stream_read::StreamRead::request(&stage, executor)?;
            stages.push(
                SafetyPreflightStage::preview(executor, "stream read", read, false, false, path)
                    .await,
            );
        }
        if !stage.needs_pipeline_input {
            command.canonicalize_arguments(&mut stage, executor).await?;
            match command.shell_command() {
                Some(ShellCommand::Open(open)) => {
                    stage.resources.push(
                        crate::file_open_target::FileOpenTarget::pin(
                            &open.path,
                            open.mode,
                            rule_store.directory(),
                        )?
                        .descriptor()?,
                    );
                }
                Some(ShellCommand::Files(crate::FilesArgs {
                    command: crate::FilesCommand::List(list),
                })) => {
                    stage.resources.push(
                        crate::file_list_target::FileListTarget::pin(
                            &list.path,
                            rule_store.directory(),
                        )?
                        .descriptor()?,
                    );
                }
                _ => {}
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
        if let Some(ShellCommand::Scope(scope)) = command.shell_command() {
            match scope.command {
                ScopeSubcommand::Push(_) => bindings.push(BTreeMap::new()),
                ScopeSubcommand::Pop(_) => {
                    eyre::ensure!(bindings.len() > 1, "Cannot pop root scope");
                    bindings.pop();
                }
            }
        }
        if let Some(ShellCommand::Variable(var)) = command.shell_command() {
            let frame = bindings
                .last_mut()
                .ok_or_else(|| eyre::eyre!("Missing scope"))?;
            match &var.command {
                VariableSubcommand::Set(a) => {
                    frame.insert(
                        a.name.trim().into(),
                        Some(if a.json.is_none() {
                            prior.clone()
                        } else {
                            PreflightInput::result(&stage, behavior)?
                        }),
                    );
                }
                VariableSubcommand::Unset(a) => {
                    frame.remove(a.name.trim());
                    if bindings.len() == 1 {
                        bindings[0].insert(a.name.trim().into(), None);
                    }
                }
                VariableSubcommand::Show(_) => {
                    if let Some(value) = loaded {
                        return Ok(value);
                    }
                }
            }
        }
        if let PipelineBehavior::Forward(action) = behavior {
            return Ok(prior.forwarded(action));
        }
        if let PipelineBehavior::Load(name) = behavior
            && let Some(value) = variables.and_then(|vars| vars.get(name))
        {
            return PreflightInput::value(value);
        }
        if let Some(ShellCommand::Open(_)) = command.shell_command()
            && let Some(mut resource) = stage.resources.first().cloned()
        {
            resource.kind = ResourceKind::LiveFileHandle;
            resource.owner = executor.caller().clone();
            resource.rights = std::mem::take(&mut resource.required_rights);
            return PreflightInput::producer(resource);
        }
        if stage.streams_rows {
            return PreflightInput::producer(ResourceDescriptor {
                kind: ResourceKind::LiveStreamHandle,
                id: stage.operation_name.clone(),
                owner: executor.caller().clone(),
                live_handle_id: None,
                generation: 0,
                rights: vec![
                    ResourceCapabilityRight::Read,
                    ResourceCapabilityRight::Subscribe,
                    ResourceCapabilityRight::Control,
                ],
                required_rights: vec![],
                revoked: false,
                label: None,
            });
        }
        let children = command.children()?;
        if let ShellChildren::Block(body) = children {
            let scoped = if executor.caller().is_human() {
                Some(crate::ShellRunAs::Agent.scoped(executor, rule_store)?)
            } else {
                None
            };
            return Self::inspect(
                body,
                scoped.as_ref().unwrap_or(executor),
                variables,
                prior,
                path,
                stages,
                bindings,
                rule_store,
            )
            .await;
        }
        if let ShellChildren::Branch { condition, yes, no } = children {
            let mut outputs = PreflightInput::default();
            let predicate = Self::inspect(
                condition,
                executor,
                variables,
                prior.clone(),
                &format!("{path}if condition / "),
                stages,
                bindings,
                rule_store,
            )
            .await?;
            let base = bindings.clone();
            for (label, branch) in [("then", yes.as_ref()), ("else", no.as_ref())] {
                let result = if let Some(branch) = branch {
                    let path = format!("{path}if {label} / ");
                    let mut branch_vars = base.clone();
                    let output = Self::inspect(
                        branch,
                        executor,
                        variables,
                        prior.clone(),
                        &path,
                        stages,
                        &mut branch_vars,
                        rule_store,
                    )
                    .await?;
                    for (frame, values) in bindings.iter_mut().zip(branch_vars) {
                        for (name, value) in values {
                            if let Some(mut value) = value {
                                value.under_condition(&predicate);
                                frame
                                    .entry(name)
                                    .or_default()
                                    .get_or_insert_default()
                                    .join(value);
                            }
                        }
                    }
                    output
                } else {
                    prior.clone()
                };
                outputs.join(result);
            }
            outputs.under_condition(&predicate);
            return Ok(outputs);
        }
        let rows = planned_rows.unwrap_or_else(|| children.pipelines());
        if !rows.is_empty() {
            let child = format!("{path}{} row / ", stage.command);
            let inner = Box::pin(Self::rows(
                rows, executor, variables, &child, stages, &prior, bindings, rule_store,
            ))
            .await?;
            stage.argument_provenance.insert(
                cloud_terrastodon_execution::FieldProvenancePath::parse("row")?,
                inner.lineage(),
            );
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
        stages: &mut Vec<SafetyPreflightStage>,
    ) -> Result<()> {
        stages.push(
            SafetyPreflightStage::preview(
                executor,
                &stage.command,
                stage.decision_for_executor(executor),
                true,
                deferred,
                path,
            )
            .await,
        );
        Ok(())
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Rows inherit the enclosing pipeline's authorization and input bindings"
    )]
    async fn rows(
        pipelines: &[Vec<ShellReviewStep>],
        parent: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        path: &str,
        stages: &mut Vec<SafetyPreflightStage>,
        outer: &PreflightInput,
        bindings: &Bindings,
        rule_store: &AgentApprovalStore,
    ) -> Result<PreflightInput> {
        let mut outputs = PreflightInput::default();
        for pipeline in pipelines {
            let mut local = bindings.clone();
            let mut prior = outer.clone();
            for (index, step) in pipeline.iter().enumerate() {
                let executor = parent;
                match step {
                    ShellReviewStep::Concrete(command, plan) => {
                        let stage = command.review(None, plan.as_deref())?;
                        if !stage.will_execute {
                            continue;
                        }
                        prior = Self::command(
                            command.args(),
                            plan.as_ref()
                                .and_then(|plan| plan.rows_at(command.position)),
                            stage,
                            executor,
                            variables,
                            prior,
                            index + 1 == pipeline.len(),
                            path,
                            stages,
                            &mut local,
                            rule_store,
                        )
                        .await?;
                    }
                    ShellReviewStep::Row(stage, nested) => {
                        Self::report(stage, executor, false, path, stages).await?;
                        let child = format!("{path}{} row / ", stage.command);
                        prior = Box::pin(Self::rows(
                            nested, executor, variables, &child, stages, &prior, &local, rule_store,
                        ))
                        .await?;
                    }
                    ShellReviewStep::Deferred(command) => {
                        let mut stage = ShellReviewStep::deferred(command);
                        prior.bind_variable(&mut stage, "row")?;
                        Self::report(&stage, executor, true, path, stages).await?;
                        prior = PreflightInput::result(&stage, PipelineBehavior::Invoke)?;
                    }
                    ShellReviewStep::Provider(stage) => {
                        Self::report(stage, executor, true, path, stages).await?;
                        prior = PreflightInput::value(&CliOutput::none())?;
                    }
                }
                outputs.join(prior.clone());
            }
        }
        Ok(outputs)
    }
}
cloud_terrastodon_registry::register_thing!(SafetyPreflightArgs);
cloud_terrastodon_registry::register_agent_command!(SafetyPreflightArgs, effects = []);

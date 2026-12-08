use crate::AgentApprovalStore;
use crate::AgentCommandRule;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::PipelineInput;
use crate::ShellCommand;
use crate::ShellCommandArgs;
use crate::ShellToolResults;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliPipelineInput;
use cloud_terrastodon_app::RegisteredCliLeaf;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_registry::InvocationConstraints;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_reflect::Peek;
use figue::ToArgs;
use std::ffi::OsString;

/// The executable command selected for a parsed shell stage.
pub(crate) enum ShellStageCommand {
    Shell(ShellCommandArgs),
    Registered(Box<dyn CliCommand>),
}

impl ShellStageCommand {
    pub(crate) fn needs_pipeline_input(&self) -> bool {
        matches!(self, Self::Registered(leaf) if matches!(leaf.pipeline_input(), CliPipelineInput::Required(_)))
    }

    pub(crate) fn validate_pipeline_input(&self, input: &PipelineInput) -> Result<()> {
        let Self::Registered(leaf) = self else {
            return Ok(());
        };
        match leaf.pipeline_input() {
            CliPipelineInput::Ignored => (),
            CliPipelineInput::Forbidden => ensure!(
                !input.is_present(),
                "supply either a command argument or a pipeline value"
            ),
            CliPipelineInput::Required(expected) => match input {
                PipelineInput::Absent => {
                    return Err(eyre!(
                        "supply a command argument or pipeline input of type {}",
                        expected.type_name()
                    ));
                }
                PipelineInput::KnownShape(actual) => ensure!(
                    actual.source_shape().is_some_and(|actual| {
                        actual.is_shape(expected)
                            || ShellPipelineShape::innermost(actual)
                                .is_some_and(|inner| inner.is_shape(expected))
                    }),
                    "pipeline input must have type {}",
                    expected.type_name()
                ),
                PipelineInput::UnknownShape => (),
            },
        }
        Ok(())
    }

    pub(crate) fn bind_pipeline_input(
        &mut self,
        input: &CliOutput,
        stage: &AgentShellStage,
        position: usize,
    ) -> Result<AgentShellStage> {
        let Self::Registered(leaf) = self else {
            return Err(eyre!("the command has no pipeline binding"));
        };
        leaf.bind_pipeline_input(input)?;
        self.bound_stage(stage, position)
    }

    fn bound_stage(&self, stage: &AgentShellStage, position: usize) -> Result<AgentShellStage> {
        let parsed = CloudTerrastodonShellExpression::parse_command(
            self.bound_arguments(&stage.command)?
                .into_iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            position,
        )?;
        let bound = parsed.approval()?;
        ensure!(
            bound.command == stage.command,
            "bound arguments changed the shell command"
        );
        Ok(bound.clone())
    }

    pub(crate) async fn prepare_stage(
        &mut self,
        stage: &mut AgentShellStage,
        position: usize,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<bool> {
        if let Some(arguments) = self.planning_arguments()? {
            executor.check_agent_arguments(arguments)?;
        }
        let mut notes = Vec::new();
        let mut rule_change = None;
        let mut scope = None;
        let uses_cache = self
            .prepare(
                executor,
                tool_results,
                &mut notes,
                &mut rule_change,
                &mut scope,
            )
            .await?;
        stage.invocation_plan = self.invocation_plan().map(|plan| match &scope {
            Some(scope) => plan.with_constraints(scope),
            None => plan,
        });
        stage.show_invocation_plan();
        stage.rule_change = rule_change;
        stage.notes.extend(notes.into_iter().map(str::to_owned));
        if scope.is_some() && executor.origin() == ExecutionOrigin::Agent {
            stage.pin_exact_arguments_from(&self.bound_stage(stage, position)?)?;
        }
        stage.resolved_scope = scope;
        Ok(uses_cache)
    }

    pub(crate) fn planning_arguments(&self) -> Result<Option<Peek<'_, 'static>>> {
        match self {
            Self::Shell(args) => RegisteredCliLeaf::selected_value(Peek::new(args)),
            Self::Registered(leaf) => Ok(Some(leaf.as_ref().peek())),
        }
    }

    pub(crate) fn shell_command(&self) -> Option<&ShellCommand> {
        match self {
            Self::Shell(args) => args.command.as_ref(),
            Self::Registered(_) => None,
        }
    }

    pub(crate) fn into_shell_command(self) -> Option<ShellCommand> {
        match self {
            Self::Shell(args) => args.command,
            Self::Registered(_) => None,
        }
    }

    pub(crate) fn invocation_plan(&mut self) -> Option<InvocationPlan> {
        match self {
            Self::Shell(_) => None,
            Self::Registered(leaf) => leaf.invocation_plan(),
        }
    }

    pub(crate) fn bound_arguments(&self, command: &str) -> Result<Vec<OsString>> {
        match self {
            Self::Shell(args) => Ok(args.to_args()?),
            Self::Registered(leaf) => Ok(command
                .split_whitespace()
                .map(OsString::from)
                .chain(leaf.to_leaf_args()?)
                .collect()),
        }
    }

    pub(crate) fn static_source_shape(&mut self) -> Option<ShellPipelineShape> {
        match self {
            Self::Shell(args) => args.static_source_shape(),
            Self::Registered(leaf) => Some(ShellPipelineShape::reflected(leaf.output_shape())),
        }
    }

    async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        approval_notes: &mut Vec<&'static str>,
        rule_change: &mut Option<AgentCommandRule>,
        identity: &mut Option<InvocationConstraints>,
    ) -> Result<bool> {
        match self {
            Self::Shell(args) => {
                let (_, _, uses_cache) = args
                    .prepare(executor, tool_results, approval_notes, rule_change)
                    .await?;
                Ok(uses_cache)
            }
            Self::Registered(leaf) => {
                *identity = leaf.prepare(executor).await?;
                Ok(identity.is_some())
            }
        }
    }

    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        input: Option<CliOutput>,
        tool_results: Option<&ShellToolResults>,
        rule_store: &AgentApprovalStore,
        variables: &mut ShellVariableAccess<'_>,
    ) -> Result<CliOutput> {
        match self {
            Self::Shell(args) => {
                args.invoke(executor, input, tool_results, rule_store, variables)
                    .await
            }
            Self::Registered(leaf) => leaf.invoke_with_input(input, executor).await,
        }
    }
}

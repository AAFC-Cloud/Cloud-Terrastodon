use crate::AgentApprovalStore;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::PipelineInput;
use crate::ShellCommand;
use crate::ShellCommandArgs;
use crate::ShellCommandArgsSnapshot;
use crate::ShellRuleEngine;
use crate::ShellRuleExpression;
use crate::ShellToolResults;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliPipelineInput;
use cloud_terrastodon_app::RegisteredCliLeaf;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::InvocationDenied;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::start_canonicalizing_arguments;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_reflect::Peek;
use figue::ToArgs;
use jiff::Timestamp;
use std::ffi::OsString;
use std::path::PathBuf;

/// The executable command selected for a parsed shell stage.
pub(crate) enum ShellStageCommand {
    Foreign(Box<crate::foreign_invocation::ForeignInvocation>),
    Shell(
        ShellCommandArgs,
        Option<Box<crate::file_open_target::FileOpenTarget>>,
    ),
    Registered(Box<dyn CliCommand>),
}

impl ShellStageCommand {
    pub(crate) fn streams_rows(&self) -> bool {
        match self {
            Self::Foreign(call) => call.streaming,
            Self::Registered(leaf) => leaf.streams_rows(),
            Self::Shell(..) => match self.shell_command() {
                Some(ShellCommand::Mod(_)) => true,
                Some(ShellCommand::Job(args)) => {
                    matches!(&args.command, crate::job_command::JobSubcommand::Watch(_))
                }
                Some(ShellCommand::Notebook(args)) => {
                    matches!(&args.command, crate::NotebookCommand::Event(_))
                }
                Some(ShellCommand::Agent(args)) => match &args.command {
                    crate::AgentCommand::Chat(chat) => {
                        matches!(&chat.command,crate::agent_chat::AgentChatCommand::Event(event) if matches!(&event.command,crate::agent_chat::AgentChatEventCommand::Watch(_)))
                    }
                    crate::AgentCommand::Window(window) => matches!(
                        &window.command,
                        crate::agent_window_cli::AgentWindowCommand::Event(_)
                    ),
                    _ => false,
                },
                _ => false,
            },
        }
    }

    pub(crate) fn admits_operation_at_dispatch(&self) -> bool {
        match self {
            Self::Foreign(_) => true,
            Self::Registered(leaf) => leaf.admits_operation_at_dispatch(),
            Self::Shell(..) => false,
        }
    }

    pub(crate) fn needs_pipeline_input(&self) -> bool {
        matches!(self.shell_command(),Some(ShellCommand::Open(a)) if a.path.as_os_str()=="$_")
            || matches!(self, Self::Registered(leaf) if matches!(leaf.pipeline_input(), CliPipelineInput::Required(_)))
            || matches!(self, Self::Foreign(call) if call.pipeline_text.is_some())
    }

    pub(crate) fn validate_pipeline_input(&self, input: &PipelineInput) -> Result<()> {
        use facet::Facet;
        let requirement = match self {
            Self::Registered(leaf) => leaf.pipeline_input(),
            Self::Foreign(call) if call.pipeline_text.is_some() => {
                CliPipelineInput::Required(String::SHAPE)
            }
            Self::Foreign(_) => CliPipelineInput::Forbidden,
            Self::Shell(..) => return Ok(()),
        };
        match requirement {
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
        if let Self::Shell(args, _) = self
            && let Some(ShellCommand::Open(a)) = &mut args.command
        {
            let value = input.peek_facet().ok_or_else(|| eyre!("Expected path"))?;
            a.path = value.get::<PathBuf>()?.clone();
            a.validate()?;
            return self.bound_stage(stage, position);
        }
        if let Self::Foreign(call) = self {
            return call.bind_text(input, stage);
        }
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

    pub(crate) fn args_snapshot(&self) -> Option<ShellCommandArgsSnapshot> {
        match self {
            Self::Foreign(_) => None,
            Self::Shell(..) => None,
            Self::Registered(leaf) => leaf.args_output().map(ShellCommandArgsSnapshot::new),
        }
    }

    pub(crate) async fn canonicalize_arguments(
        &self,
        stage: &mut AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<()> {
        let canonicalized = {
            let future = self
                .planning_arguments()?
                .map(|arguments| start_canonicalizing_arguments(arguments, executor));
            match future {
                Some(future) => Some(future.await?),
                None => None,
            }
        };
        if let Some(canonicalized) = canonicalized {
            stage.canonical_arguments = Some(canonicalized.canonical);
            stage.presented_arguments = Some(canonicalized.presented);
        }
        if let Some(snapshot) = self.args_snapshot() {
            stage.args_snapshot = Some(snapshot);
        }
        Ok(())
    }

    pub(crate) async fn prepare_stage(
        &mut self,
        stage: &mut AgentShellStage,
        position: usize,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<bool> {
        if let Self::Shell(args, pin) = self
            && let Some(ShellCommand::Open(open)) = &mut args.command
        {
            let target = crate::file_open_target::FileOpenTarget::pin(&open.path, open.mode)?;
            stage.resources = vec![target.descriptor()?];
            *pin = Some(Box::new(target));
        }
        self.canonicalize_arguments(stage, executor).await?;

        let decision_request = stage.decision_for_executor(executor);
        if stage.requires_mod_admission() {
            // No provider code, account resolution or filesystem mutation in
            // preparation. Consume any single-use grant only at dispatch.
        } else if executor.has_authorization_policies() {
            executor
                .inspect_authorization_request(&decision_request)
                .await?;
        } else if executor.origin() == ExecutionOrigin::Agent {
            let built_in_engine = ShellRuleEngine::with_shipped_built_ins()?;
            if let OperationAuthorizationDecision::Deny(deny) = built_in_engine
                .evaluate_at(&decision_request, Timestamp::now(), executor.cancellation())
                .await?
            {
                return Err(InvocationDenied::new(deny.reason).into());
            }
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
        stage.invocation_plan = self.invocation_plan();
        stage.show_invocation_plan();
        stage.rule_change = rule_change;
        stage.notes.extend(notes.into_iter().map(str::to_owned));
        if scope.is_some() && executor.origin() == ExecutionOrigin::Agent {
            let mut bound = self.bound_stage(stage, position)?;
            self.canonicalize_arguments(&mut bound, executor).await?;
            stage.pin_exact_arguments_from(&bound)?;
        }
        stage.resolved_scope = scope;
        Ok(uses_cache)
    }

    pub(crate) fn planning_arguments(&self) -> Result<Option<Peek<'_, 'static>>> {
        match self {
            Self::Foreign(_) => Ok(None),
            Self::Shell(args, _) => RegisteredCliLeaf::selected_value(Peek::new(args)),
            Self::Registered(leaf) => Ok(Some(leaf.as_ref().peek())),
        }
    }

    pub(crate) fn shell_command(&self) -> Option<&ShellCommand> {
        match self {
            Self::Foreign(_) => None,
            Self::Shell(args, _) => args.command.as_ref(),
            Self::Registered(_) => None,
        }
    }

    pub(crate) fn into_shell_command(self) -> Option<ShellCommand> {
        match self {
            Self::Foreign(_) => None,
            Self::Shell(args, _) => args.command,
            Self::Registered(_) => None,
        }
    }

    pub(crate) fn invocation_plan(&mut self) -> Option<InvocationPlan> {
        match self {
            Self::Foreign(call) => Some(call.plan.clone()),
            Self::Shell(..) => None,
            Self::Registered(leaf) => leaf.invocation_plan(),
        }
    }

    pub(crate) fn bound_arguments(&self, command: &str) -> Result<Vec<OsString>> {
        match self {
            Self::Foreign(_) => Err(eyre!("provider arguments are already bound")),
            Self::Shell(args, _) => Ok(args.to_args()?),
            Self::Registered(leaf) => Ok(command
                .split_whitespace()
                .map(OsString::from)
                .chain(leaf.to_leaf_args()?)
                .collect()),
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match self {
            Self::Foreign(call) => call.shape(),
            Self::Shell(args, _) => args.static_source_shape(),
            Self::Registered(leaf) => Some(ShellPipelineShape::reflected(leaf.output_shape())),
        }
    }

    async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        approval_notes: &mut Vec<&'static str>,
        rule_change: &mut Option<ShellRuleExpression>,
        identity: &mut Option<ResolvedAuthenticationScope>,
    ) -> Result<bool> {
        match self {
            Self::Foreign(_) => Ok(false),
            Self::Shell(args, _) => {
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
            Self::Foreign(call) => call.invoke(executor).await,
            Self::Shell(
                ShellCommandArgs {
                    command: Some(ShellCommand::Open(open)),
                },
                Some(target),
            ) => open.invoke(executor, rule_store, *target),
            Self::Shell(args, _) => {
                Box::pin(args.invoke(executor, input, tool_results, rule_store, variables)).await
            }
            Self::Registered(leaf) => leaf.invoke_with_input(input, executor).await,
        }
    }
}

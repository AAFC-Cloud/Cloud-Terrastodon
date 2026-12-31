use crate::AgentApprovalStore;
use crate::AgentShellStage;
use crate::CallCommand;
use crate::FilesArgs;
use crate::FilesCommand;
use crate::PipelineInput;
use crate::SafetyArgs;
use crate::SafetyCommand;
use crate::ShellCommand;
use crate::ShellCommandArgs;
use crate::ShellCommandArgsSnapshot;
use crate::ShellRuleEngine;
use crate::ShellRuleExpression;
use crate::ShellToolResults;
use crate::file_list_target::FileListTarget;
use crate::file_open_target::FileOpenTarget;
use crate::hidden_log_denied::HiddenLogDenied;
use crate::pinned_file_target::PinnedFileTarget;
use crate::shell_children::ShellChildren;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_variable_access::ShellVariableAccess;
use crate::stream_pipeline::StreamPipeline;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliPipelineInput;
use cloud_terrastodon_app::RegisteredCliLeaf;
use cloud_terrastodon_execution::CallerPrincipal;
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
#[cfg(test)]
use figue::ToArgs;
use jiff::Timestamp;
#[cfg(test)]
use std::ffi::OsString;
use std::path::PathBuf;

/// The executable command selected for a parsed shell stage.
pub(crate) enum ShellStageCommand {
    Foreign(Box<crate::foreign_invocation::ForeignInvocation>),
    Shell(
        Box<ShellCommandArgs>,
        Option<PinnedFileTarget>,
        std::sync::OnceLock<Box<ShellChildren>>,
    ),
    Registered(Box<dyn CliCommand>),
}

impl ShellStageCommand {
    pub(crate) fn check_logging(&self, hidden: bool) -> Result<()> {
        if hidden
            && matches!(
                self.shell_command(),
                Some(
                    ShellCommand::Info(_)
                        | ShellCommand::Debug(_)
                        | ShellCommand::Warn(_)
                        | ShellCommand::Error(_)
                        | ShellCommand::Trace(_)
                )
            )
        {
            eyre::bail!(HiddenLogDenied);
        }
        Ok(())
    }

    /// The named operand and the reflected field that acquires its lineage.
    pub(crate) fn variable_reads(&self) -> Vec<(&'static str, &str)> {
        match self.shell_command() {
            Some(ShellCommand::Variable(var)) => {
                if let crate::variable_command::VariableSubcommand::Show(show) = &var.command {
                    vec![("name", &show.name)]
                } else {
                    vec![]
                }
            }
            Some(ShellCommand::SetDiff(args)) => vec![("against", &args.against)],
            Some(ShellCommand::Agent(args)) => {
                if let crate::AgentCommand::Chat(chat) = &args.command
                    && let crate::agent_chat::AgentChatCommand::Fork(fork) = &chat.command
                {
                    fork.copied_variables()
                        .iter()
                        .map(|s| ("copy_variable", s.trim_start_matches('$')))
                        .collect()
                } else {
                    vec![]
                }
            }
            _ => vec![],
        }
    }

    pub(crate) fn reads_workspace(&self, name: &str) -> bool {
        if self
            .variable_reads()
            .into_iter()
            .any(|(_, n)| n.trim() == name)
        {
            return true;
        }
        match self.shell_command() {
            Some(ShellCommand::Variable(args)) => matches!(&args.command,
                crate::variable_command::VariableSubcommand::Unset(unset) if unset.name.trim() == name),

            // These commands receive a snapshot for an independent program.
            Some(
                ShellCommand::Notebook(_)
                | ShellCommand::Safety(SafetyArgs {
                    command: SafetyCommand::Preflight(_),
                }),
            ) => true,
            _ => self
                .children()
                .map_or(true, |children| children.reads(name)),
        }
    }

    pub(crate) fn children(&self) -> Result<&ShellChildren> {
        let Self::Shell(args, _, cell) = self else {
            return Ok(&ShellChildren::Leaf);
        };
        if cell.get().is_none() {
            let command = args
                .command
                .as_ref()
                .ok_or_else(|| eyre!("Missing shell command"))?;
            let _ = cell.set(Box::new(ShellChildren::lower(command)?));
        }
        cell.get()
            .map(Box::as_ref)
            .ok_or_else(|| eyre!("Child plan unavailable"))
    }

    pub(crate) fn stream_query(&self) -> Option<crate::job_query::JobQuery<'_>> {
        match self.shell_command()? {
            ShellCommand::Job(args) => Some(args.query()),
            ShellCommand::Stream(args) => Some(args.query()),
            _ => None,
        }
    }

    pub(crate) fn admits_operation_at_dispatch(&self) -> bool {
        match self {
            Self::Foreign(_) => true,
            Self::Registered(leaf) => leaf.admits_operation_at_dispatch(),
            // These resolve a specific set of live targets immediately before admission.
            Self::Shell(..) => {
                self.stream_query().is_some()
                    || matches!(
                        self.shell_command(),
                        Some(ShellCommand::Cancel(_) | ShellCommand::Snapshot(_))
                    )
            }
        }
    }

    pub(crate) fn needs_pipeline_input(&self) -> bool {
        matches!(
            self.shell_command(),
            Some(ShellCommand::Open(a)) if a.path.as_os_str() == "$_"
        ) || matches!(
            self.shell_command(),
            Some(ShellCommand::Files(FilesArgs {
                command: FilesCommand::List(a),
            })) if a.path.as_os_str() == "$_"
        ) || matches!(self, Self::Registered(leaf) if matches!(leaf.pipeline_input(), CliPipelineInput::Required { .. }))
            || matches!(self, Self::Foreign(call) if call.pipeline_text.is_some())
    }

    pub(crate) fn accepts_stream_input(&self) -> bool {
        matches!(self, Self::Foreign(call) if call.accepts_stream_input)
    }

    pub(crate) fn validate_pipeline_input(&self, input: &PipelineInput) -> Result<()> {
        use facet::Facet;
        let requirement = match self {
            Self::Registered(leaf) => leaf.pipeline_input(),
            Self::Foreign(call) if call.accepts_stream_input => {
                ensure!(
                    input.is_present(),
                    "supply text or pipe a stream into {}",
                    call.command_name()
                );
                return Self::validate_stream_text_input(input);
            }
            Self::Foreign(call) if call.pipeline_text.is_some() => {
                return Self::validate_shape(input, String::SHAPE);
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
            CliPipelineInput::Required { shape, .. } => return Self::validate_shape(input, shape),
        }
        Ok(())
    }

    fn validate_stream_text_input(input: &PipelineInput) -> Result<()> {
        use facet::Def;
        use facet::Facet;
        use facet::ScalarType;
        use facet_value::Value;

        fn shape_carries_text(shape: &'static facet::Shape) -> bool {
            let Some(inner) = ShellPipelineShape::innermost(shape) else {
                return false;
            };
            if matches!(inner.def, Def::DynamicValue(_))
                || inner.is_shape(Value::SHAPE)
                || matches!(
                    inner.scalar_type(),
                    Some(ScalarType::Str | ScalarType::String | ScalarType::CowStr)
                )
            {
                return true;
            }
            if let Some(item) = ShellPipelineShape::item(inner) {
                return shape_carries_text(item);
            }
            crate::SelectCommand::selectable_fields(inner).any(|field| {
                matches!(field.effective_name(), "text" | "token" | "value")
                    && shape_carries_text(field.shape())
            })
        }

        match input {
            PipelineInput::Absent => Err(eyre!("supply text or pipe a text stream")),
            PipelineInput::UnknownShape => Ok(()),
            PipelineInput::KnownShape(actual) => {
                let valid = match actual {
                    ShellPipelineShape::List(item) => shape_carries_text(item),
                    ShellPipelineShape::Reflected {
                        value,
                        pipeline_rows,
                    } => shape_carries_text(pipeline_rows.unwrap_or(*value)),
                    ShellPipelineShape::Serialized(value) => shape_carries_text(value),
                    ShellPipelineShape::Projection { fields, .. } => {
                        fields.iter().any(|(name, shape)| {
                            matches!(name.as_str(), "text" | "token" | "value")
                                && shape_carries_text(shape)
                        })
                    }
                    ShellPipelineShape::Foreign(foreign) => {
                        foreign.is_string()
                            || foreign
                                .row_input()
                                .is_some_and(|(_, item, _)| shape_carries_text(item))
                            || foreign.record_fields().is_some_and(|fields| {
                                fields.iter().any(|field| {
                                    matches!(field.as_str(), "text" | "token" | "value")
                                })
                            })
                    }
                };
                ensure!(
                    valid,
                    "streaming pipeline input must yield String values or records with a text, token, or value field"
                );
                Ok(())
            }
        }
    }
    fn validate_shape(input: &PipelineInput, expected: &'static facet::Shape) -> Result<()> {
        match input {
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
        }
        Ok(())
    }

    pub(crate) fn restore_operand(&self, encoded: &str) -> Result<CliOutput> {
        let requirement = match self {
            Self::Registered(leaf) => leaf.pipeline_input(),
            Self::Foreign(_) => CliPipelineInput::required::<String>("text"),
            Self::Shell(..) if self.needs_pipeline_input() => {
                CliPipelineInput::required::<PathBuf>("path")
            }
            _ => CliPipelineInput::Forbidden,
        };
        let CliPipelineInput::Required { restore, .. } = requirement else {
            return Err(eyre!("Stage no longer accepts pipeline input"));
        };
        restore(encoded)
    }

    pub(crate) fn bind_pipeline_input(
        &mut self,
        input: &CliOutput,
        mut stage: AgentShellStage,
    ) -> Result<AgentShellStage> {
        let field = match self {
            Self::Shell(args, ..) => {
                if let Some(ShellCommand::Call(call)) = &args.command {
                    stage.invocation_plan =
                        Some(CallCommand::invocation_plan(call.resolve(input)?));
                    stage.needs_pipeline_input = false;
                    // A receiver remains pipeline input. It is never a call argument.
                    return Ok(stage);
                }
                let bound_path = input
                    .peek_facet()
                    .ok_or_else(|| eyre!("Expected path"))?
                    .get::<PathBuf>()?
                    .clone();
                match &mut args.command {
                    Some(ShellCommand::Open(open)) => {
                        open.path = bound_path;
                        open.validate()?;
                    }
                    Some(ShellCommand::Files(FilesArgs {
                        command: FilesCommand::List(list),
                    })) => {
                        list.path = bound_path;
                        list.validate()?;
                    }
                    _ => return Err(eyre!("missing path binding")),
                }
                "path".to_owned()
            }
            Self::Foreign(call) => {
                let field = call
                    .pipeline_text
                    .clone()
                    .ok_or_else(|| eyre!("missing provider binding"))?;
                stage = call.bind_text(input, &stage)?;
                field
            }
            Self::Registered(leaf) => {
                let CliPipelineInput::Required { field, .. } = leaf.pipeline_input() else {
                    return Err(eyre!("missing pipeline binding"));
                };
                leaf.bind_pipeline_input(input)?;
                field.to_owned()
            }
        };
        stage.needs_pipeline_input = false;
        stage.mark_bound_argument(&field)?;
        if !matches!(self, Self::Foreign(_)) {
            // Presentation only. Authorization and invocation both use the bound leaf.
            let value = input.peek_facet().ok_or_else(|| eyre!("Missing operand"))?;
            stage.invocation.push_str(&format!(
                " [{field} = {}]",
                facet_json::peek_to_string(value.innermost_peek())?
            ));
        }
        Ok(stage)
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
            for resource in canonicalized.resources {
                if !stage.resources.contains(&resource) {
                    stage.resources.push(resource);
                }
            }
            if let Some(field) = stage
                .pipeline_input
                .as_ref()
                .and_then(|input| input.bound_field.as_ref())
            {
                let value = canonicalized
                    .canonical
                    .value
                    .as_object()
                    .and_then(|args| args.get(field.as_str()))
                    .ok_or_else(|| eyre!("Missing declared pipeline field {field}"))?;
                stage.arguments.insert(
                    field.clone(),
                    value
                        .as_string()
                        .map(|s| s.as_str().to_owned())
                        .unwrap_or(facet_json::to_string(value)?),
                );
            }
            stage.canonical_arguments = Some(canonicalized.canonical);
            stage.presented_arguments = Some(canonicalized.presented);
        }
        if let Some(snapshot) = self.args_snapshot() {
            stage.args_snapshot = Some(snapshot);
        }
        Ok(())
    }

    // A caller can prepare a standalone plan and supply an embedded store
    // only when invoking it. Check that store before spending a permit too.
    pub(crate) fn verify_file_store(&self, store: &AgentApprovalStore) -> Result<()> {
        if let Self::Shell(_, Some(target), _) = self {
            target.verify_store(store.directory())?;
        }
        Ok(())
    }

    pub(crate) async fn prepare_stage(
        &mut self,
        stage: &mut AgentShellStage,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        rule_store: &AgentApprovalStore,
    ) -> Result<bool> {
        if let Self::Shell(args, pin, _) = self {
            match &mut args.command {
                Some(ShellCommand::Open(open)) => {
                    let target =
                        FileOpenTarget::pin(&open.path, open.mode, rule_store.directory())?;
                    stage.resources = vec![target.descriptor()?];
                    *pin = Some(PinnedFileTarget::Open(Box::new(target)));
                }
                Some(ShellCommand::Files(FilesArgs {
                    command: FilesCommand::List(list),
                })) => {
                    let target = FileListTarget::pin(&list.path, rule_store.directory())?;
                    stage.resources = vec![target.descriptor()?];
                    *pin = Some(PinnedFileTarget::List(Box::new(target)));
                }
                _ => {}
            }
        }
        self.canonicalize_arguments(stage, executor).await?;

        let decision_request = stage.decision_for_executor(executor);
        if matches!(executor.caller(), CallerPrincipal::AgentChat { .. }) {
            // ChatReview first restores the durable attempt IDs and evaluates
            // the whole proposal, including denials that need disclosure review.
            // Registered providers must wait until dispatch for that decision.
            if matches!(self, Self::Registered(_)) {
                stage.invocation_plan = self.invocation_plan();
                stage.show_invocation_plan();
                stage.deferred_preparation = true;
                return Ok(true);
            }
        } else if stage.requires_mod_admission() {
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
                return Err(InvocationDenied::new(deny.format_diagnostic()).into());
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
        // Shell plans are resolved by the pipeline planner. Only provider and
        // CLI plans can be refined by argument or credential binding.
        if !matches!(self, Self::Shell(..)) {
            stage.invocation_plan = self.invocation_plan();
        }
        stage.show_invocation_plan();
        stage.rule_change = rule_change;
        stage.notes.extend(notes.into_iter().map(str::to_owned));
        if scope.is_some() && executor.origin() == ExecutionOrigin::Agent {
            let mut bound = stage.clone();
            self.canonicalize_arguments(&mut bound, executor).await?;
            stage.pin_exact_arguments_from(&bound)?;
        }
        stage.resolved_scope = scope;
        Ok(uses_cache)
    }

    /// Bind an approved chat proposal to credentials only after consulting the
    /// current profile, parent policies and the restored single-use grant.
    pub(crate) async fn prepare_approved(
        &mut self,
        stage: &mut AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<()> {
        let Self::Registered(leaf) = self else {
            return Err(eyre!("Only a registered command can defer preparation"));
        };
        ensure!(
            executor.has_agent_profile(),
            "Chat dispatch requires an active profile"
        );
        let request = stage.decision_for_executor(executor);
        executor.inspect_authorization_request(&request).await?;
        let scope = leaf.prepare(executor).await?;
        let mut bound = stage.clone();
        bound.invocation_plan = self.invocation_plan();
        self.canonicalize_arguments(&mut bound, executor).await?;
        ensure!(
            bound.canonical_arguments == stage.canonical_arguments
                && bound.resources == stage.resources
                && bound.subspace_snapshot() == stage.subspace_snapshot(),
            "Invocation changed after approval. Review the resolved arguments again."
        );
        stage.pin_exact_arguments_from(&bound)?;
        stage.resolved_scope = scope;
        stage.deferred_preparation = false;
        Ok(())
    }

    pub(crate) fn planning_arguments(&self) -> Result<Option<Peek<'_, 'static>>> {
        match self {
            Self::Foreign(_) => Ok(None),
            Self::Shell(args, ..) => RegisteredCliLeaf::selected_value(Peek::new(args.as_ref())),
            Self::Registered(leaf) => Ok(Some(leaf.as_ref().peek())),
        }
    }

    pub(crate) fn shell_command(&self) -> Option<&ShellCommand> {
        match self {
            Self::Foreign(_) => None,
            Self::Shell(args, ..) => args.command.as_ref(),
            Self::Registered(_) => None,
        }
    }

    pub(crate) fn into_shell_command(self) -> Option<ShellCommand> {
        match self {
            Self::Foreign(_) => None,
            Self::Shell(args, ..) => args.command,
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

    #[cfg(test)]
    pub(crate) fn bound_arguments(&self, command: &str) -> Result<Vec<OsString>> {
        match self {
            Self::Foreign(_) => Err(eyre!("provider arguments are already bound")),
            Self::Shell(args, ..) => Ok(args.to_args()?),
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
            Self::Shell(args, ..) => args.static_source_shape(),
            Self::Registered(leaf) => {
                let shape = leaf.output_shape();
                if leaf.streams_rows()
                    && ShellPipelineShape::innermost(shape)
                        .and_then(ShellPipelineShape::item)
                        .is_none()
                {
                    Some(ShellPipelineShape::List(shape))
                } else {
                    Some(ShellPipelineShape::reflected(shape))
                }
            }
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
        if let ShellChildren::Rows { program, .. } = self.children()? {
            return program.admit(executor);
        }
        match self {
            Self::Foreign(_) => Ok(false),
            Self::Shell(args, ..) => {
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
        stream_input: Option<StreamPipeline>,
        tool_results: Option<&ShellToolResults>,
        rule_store: &AgentApprovalStore,
        variables: &mut ShellVariableAccess<'_>,
    ) -> Result<CliOutput> {
        match self {
            Self::Foreign(call) => {
                call.invoke(executor, input, stream_input, variables, rule_store)
                    .await
            }
            Self::Shell(args, target, children) => match (*args, target) {
                (
                    ShellCommandArgs {
                        command: Some(ShellCommand::Open(open)),
                    },
                    Some(PinnedFileTarget::Open(target)),
                ) => open.invoke(executor, rule_store, *target),
                (
                    ShellCommandArgs {
                        command:
                            Some(ShellCommand::Files(FilesArgs {
                                command: FilesCommand::List(list),
                            })),
                    },
                    Some(PinnedFileTarget::List(target)),
                ) => list.invoke(executor, rule_store, *target),
                (args, None) => {
                    let children = children
                        .into_inner()
                        .ok_or_else(|| eyre!("Missing executable child plan"))?;
                    Box::pin(args.invoke(
                        executor,
                        input,
                        tool_results,
                        rule_store,
                        variables,
                        *children,
                    ))
                    .await
                }
                _ => Err(eyre!(
                    "A pinned file target requires a matching file command"
                )),
            },
            Self::Registered(leaf) => leaf.invoke_with_input(input, executor).await,
        }
    }
}

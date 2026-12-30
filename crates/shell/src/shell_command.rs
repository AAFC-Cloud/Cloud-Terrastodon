use crate::AccountCommand;
use crate::AgentApprovalStore;
use crate::AgentArgs;
use crate::AgentShellCommand;
use crate::CallCommand;
use crate::CloudTerrastodonShellContext;
use crate::DenyCommand;
use crate::EchoCommand;
use crate::FilesArgs;
use crate::FilesCommand;
use crate::HelpCommand;
use crate::IfCommand;
use crate::NotebookArgs;
use crate::OpenCommand;
use crate::PathArgs;
use crate::PermitCommand;
use crate::ReadCommand;
use crate::RepoArgs;
use crate::RepoCommand;
use crate::RepoLocationRecord;
use crate::RequestCommand;
use crate::RuleEvaluationContext;
use crate::SafetyArgs;
use crate::ShellRuleExpression;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::TimeCommand;
use crate::TutorCommand;
use crate::UiArgs;
use crate::WriteCommand;
use crate::as_command::AsCommand;
use crate::assert_command::AssertCommand;
use crate::chars_command::CharsCommand;
use crate::count_command::CountCommand;
use crate::debug_command::DebugCommand;
use crate::disclose_command::DiscloseCommand;
use crate::error_command::ErrorCommand;
use crate::extend_command::ExtendCommand;
use crate::field_command::FieldCommand;
use crate::find_command::FindCommand;
use crate::flatten_command::FlattenCommand;
use crate::for_each_command::ForEachCommand;
use crate::from_command::FromCommand;
use crate::hide_command::HideCommand;
use crate::info_command::InfoCommand;
use crate::is_command::IsCommand;
use crate::last_command::LastCommand;
use crate::limit_command::LimitCommand;
use crate::lines_command::LinesCommand;
use crate::map_command::MapCommand;
use crate::result_projection::ResultProjection;
use crate::reverse_command::ReverseCommand;
use crate::scope_command::ScopeCommand;
use crate::select_command::SelectCommand;
use crate::set_diff_command::SetDiffCommand;
use crate::shape_command::ShapeCommand;
use crate::shell_children::ShellChildren;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_variable_access::ShellVariableAccess;
use crate::sort_command::SortCommand;
use crate::substring_command::SubstringCommand;
use crate::tool_result_command::ToolResultCommand;
use crate::trace_command::TraceCommand;
use crate::try_command::TryCommand;
use crate::unique_command::UniqueCommand;
use crate::value_command::ValueCommand;
use crate::variable_command::VariableCommand;
use crate::warn_command::WarnCommand;
use crate::where_command::WhereCommand;
use crate::where_variant_command::WhereVariantCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::DisclosurePolicy;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::ResourceDescriptor;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use std::path::PathBuf;
use tracing::Level;

/// Arguments for one command in the standalone Cloud Terrastodon shell.
#[derive(Facet)]
pub struct ShellCommandArgs {
    #[facet(figue::subcommand, default)]
    pub command: Option<ShellCommand>,
}

#[derive(Facet)]
#[repr(u8)]
pub enum ShellCommand {
    /// Locate configured checkouts.
    Repo(RepoArgs),
    /// Build paths without touching disk.
    Path(PathArgs),
    /// List entries in an absolute directory path without modifying files.
    Files(FilesArgs),
    /// Open an absolute file path as a scoped capability.
    Open(OpenCommand),
    /// Read lines, Unicode scalars or bytes from a file.
    Read(ReadCommand),
    /// Write text through a writable file handle.
    Write(WriteCommand),
    /// Learn CT commands with worked examples.
    Tutor(TutorCommand),
    /// Schedule this pipeline in the background of its session.
    Background(crate::background_command::BackgroundCommand),
    /// Cancel the producer while preserving already accepted items.
    #[facet(figue::alias = "stop")]
    Cancel(crate::cancel_command::CancelCommand),
    /// Read the items currently present without waiting for completion.
    Snapshot(crate::snapshot_command::SnapshotCommand),
    /// Subscribe to items arriving after this stage starts.
    New(crate::new_command::NewCommand),
    /// Wait for an explicit response before continuing.
    Pause(crate::pause_command::PauseCommand),
    /// Interactively choose one item from a piped collection.
    Pick(crate::PickCommand),
    /// Ask for a typed notebook variable. Use solicit NAME as TYPE.
    Solicit(crate::SolicitCommand),
    /// List or inspect jobs in this shell session.
    Job(crate::job_command::JobCommand),
    /// List or inspect streams in this shell session.
    Stream(crate::stream_command::StreamCommand),
    /// Inspect and sign in to Cloud Terrastodon accounts.
    Account(AccountCommand),
    /// Manage Agent Chat conversations, windows and instructions.
    Agent(AgentArgs),
    /// Choose how to display the previous result.
    #[facet(
        figue::alias = "to",
        figue::alias = "into",
        figue::alias = "format",
        figue::alias = "render",
        figue::alias = "display"
    )]
    As(AsCommand),
    /// Split text into rows of Unicode scalar values, including whitespace.
    Chars(CharsCommand),
    /// Count the rows in the previous command's output.
    Count(CountCommand),
    /// Keep the input private to the human.
    Hide(HideCommand),
    /// Request permission to share the input.
    Disclose(DiscloseCommand),
    Declassify(crate::declassify_command::DeclassifyCommand),
    Review(crate::review_command::ReviewCommand),
    /// Manage profiles and inspect command execution and disclosure permissions.
    Safety(SafetyArgs),
    /// Emit a debug log and keep the previous result.
    Debug(DebugCommand),
    /// Emit an authorization denial inside rule evaluation.
    Deny(DenyCommand),
    /// Require a fresh answer inside rule evaluation.
    RequireReview(crate::RequireReviewCommand),
    /// Return the supplied text, or pass through the previous result when no text is given.
    Echo(EchoCommand),
    /// Use agent permissions for subsequent stages until the next semicolon.
    RunAs(crate::RunAsCommand),
    /// Emit an error log and keep the previous result.
    Error(ErrorCommand),
    /// Add or replace fields on each input record.
    Extend(ExtendCommand),
    /// Call a pure shared-reference function registered on the input type.
    Call(CallCommand),
    /// Extract a field by its reference name.
    Field(FieldCommand),
    /// Keep matching lines or rows using a case-insensitive literal search.
    #[facet(figue::alias = "rg")]
    Find(FindCommand),
    /// Flatten a nested list or unwrap its only element.
    #[facet(figue::alias = "flat")]
    Flatten(FlattenCommand),
    /// Run a read-only expression for each scalar in the input.
    #[facet(figue::alias = "foreach")]
    ForEach(ForEachCommand),
    /// Convert text from another format, such as HTML.
    From(FromCommand),
    /// Show available commands, their arguments, or a short list of command paths.
    Help(HelpCommand),
    /// Evaluate `if { condition } { then } else { otherwise }`. The else clause is optional.
    If(IfCommand),
    /// Emit an informational log and keep the previous result.
    Info(InfoCommand),
    /// Compare the previous result with a JSON value, e.g. is >= 1 or is not null.
    Is(IsCommand),
    /// Fail unless the previous result is true or a nonempty list of true values.
    Assert(AssertCommand),
    /// Take the last N rows in their original order, defaulting to one.
    #[facet(figue::alias = "tail")]
    Last(LastCommand),
    /// Take the first N rows of the previous command's output.
    #[facet(
        figue::alias = "top",
        figue::alias = "first",
        figue::alias = "take",
        figue::alias = "head"
    )]
    Limit(LimitCommand),
    /// Split text into nonblank lines.
    Lines(LinesCommand),
    /// Associate each input item with the result of a braced expression, or select fields by name.
    Map(MapCommand),
    /// Inspect, curate, and run event-sourced Notebooks and their cells.
    #[facet(figue::alias = "nb")]
    Notebook(NotebookArgs),
    /// Follow local mod inventory changes.
    Mod(crate::mod_cli::ModWatchArgs),
    /// Emit an authorization permit inside rule evaluation.
    Permit(PermitCommand),
    /// Return the active authorization decision request inside rule evaluation.
    Request(RequestCommand),
    /// Reverse the order of the previous command's rows.
    #[facet(figue::alias = "rev")]
    Reverse(ReverseCommand),
    /// Select fields, filter text, or evaluate a braced expression on each input row.
    #[facet(figue::alias = "project", figue::alias = "get")]
    Select(SelectCommand),
    /// Compare the input collection with a stored baseline.
    SetDiff(SetDiffCommand),
    /// Describe the previous output's Facet field types up to the given depth.
    #[facet(figue::alias = "describe")]
    Shape(ShapeCommand),
    /// Sort scalar rows or order records by a field.
    #[facet(figue::alias = "by")]
    Sort(SortCommand),
    /// Extract text by zero-based character offset and optional length.
    Substring(SubstringCommand),
    /// Return the current date and time.
    #[facet(figue::alias = "date")]
    Time(TimeCommand),
    /// Access saved results in the current chat thread.
    ToolResult(ToolResultCommand),
    /// Emit a trace log and keep the previous result.
    Trace(TraceCommand),
    /// Pass through Ok or Some payloads, stopping at the first Err or None.
    #[facet(figue::alias = "unwrap")]
    Try(TryCommand),
    /// Inspect and customize Cloud Terrastodon's UI theme, locale, and action surfaces.
    Ui(UiArgs),
    /// Keep the first occurrence of each distinct row.
    #[facet(figue::alias = "distinct")]
    Unique(UniqueCommand),
    /// Use a JSON literal as pipeline input.
    Value(ValueCommand),
    /// Manage lexical variable scopes.
    Scope(ScopeCommand),
    /// Access values from a shell workspace.
    #[facet(figue::alias = "var")]
    Variable(VariableCommand),
    /// Emit a warning log and keep the previous result.
    Warn(WarnCommand),
    /// Keep rows matching a predicate. Without a predicate, extract Ok, Some or true.
    Where(WhereCommand),
    /// Extract the payload of matching enum variants in an input list.
    #[facet(figue::alias = "match")]
    WhereVariant(WhereVariantCommand),
}

impl ShellCommand {
    pub(crate) fn result_projection(&self) -> Option<ResultProjection<'_>> {
        match self {
            Self::Try(_) => Some(ResultProjection::Try),
            Self::Where(args) if args.expression.is_empty() => Some(ResultProjection::Healthy),
            Self::WhereVariant(args) if args.body.is_none() => {
                Some(ResultProjection::Match(&args.variant))
            }
            _ => None,
        }
    }

    // Figue normalizes punctuation-only names to empty strings.
    pub(crate) const SYMBOL_ALIASES: [(&str, &str); 2] = [("%", "map"), ("?", "where")];

    pub(crate) fn normalize_symbol(name: &str) -> &str {
        Self::SYMBOL_ALIASES
            .iter()
            .find_map(|&(alias, canonical)| (name == alias).then_some(canonical))
            .unwrap_or(name)
    }
}

impl ShellCommandArgs {
    /// The source schema is available without opening any account or service state.
    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match self.command.as_ref()? {
            ShellCommand::Repo(a) if matches!(a.command, RepoCommand::List(_)) => Some(
                ShellPipelineShape::reflected(Vec::<RepoLocationRecord>::SHAPE),
            ),
            ShellCommand::Repo(_) | ShellCommand::Path(_) => {
                Some(ShellPipelineShape::reflected(PathBuf::SHAPE))
            }
            ShellCommand::Tutor(_) => Some(ShellPipelineShape::reflected(String::SHAPE)),
            ShellCommand::Files(args) => match &args.command {
                FilesCommand::List(list) => {
                    Some(ShellPipelineShape::reflected(list.static_source_shape()))
                }
            },
            ShellCommand::Open(_) => Some(ShellPipelineShape::reflected(ResourceDescriptor::SHAPE)),
            ShellCommand::Account(args) => args.static_source_shape(),
            ShellCommand::Agent(args) => args.static_source_shape(),
            ShellCommand::Safety(args) => Some(args.static_source_shape()),
            ShellCommand::RequireReview(_) => Some(ShellPipelineShape::reflected(<()>::SHAPE)),
            ShellCommand::Deny(_) => Some(ShellPipelineShape::reflected(
                OperationAuthorizationDenyDetails::SHAPE,
            )),
            ShellCommand::Echo(args) => Some(args.static_source_shape()),
            ShellCommand::Help(args) => args.static_output_shape(),
            ShellCommand::Job(args) => Some(args.query().shape()),
            ShellCommand::Stream(args) => Some(args.query().shape()),
            ShellCommand::Mod(args) => Some(ShellPipelineShape::reflected(
                args.events().static_source_shape(),
            )),
            ShellCommand::Notebook(args) => args.static_source_shape(),
            ShellCommand::Permit(_) => Some(ShellPipelineShape::reflected(
                OperationAuthorizationPermitDetails::SHAPE,
            )),
            ShellCommand::Request(_) => Some(ShellPipelineShape::reflected(
                OperationAuthorizationDecisionRequest::SHAPE,
            )),
            ShellCommand::Time(args) => Some(args.static_source_shape()),
            ShellCommand::Ui(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            _ => None,
        }
    }

    pub(crate) async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        approval_notes: &mut Vec<&'static str>,
        rule_change: &mut Option<ShellRuleExpression>,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        match self
            .command
            .as_mut()
            .ok_or_else(|| eyre::eyre!("missing shell command"))?
        {
            ShellCommand::Repo(a) => {
                let command = a.prepare()?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Path(a) => {
                let command = AgentShellCommand::for_args(a.join())?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Tutor(a) => {
                let command = AgentShellCommand::for_args(a)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Files(a) => match &a.command {
                FilesCommand::List(list) => {
                    let command = AgentShellCommand::for_args(list)?;
                    Ok((command, command.name.clone(), false))
                }
            },
            ShellCommand::Open(a) => {
                let command = AgentShellCommand::for_args(a)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Read(a) => {
                let command = AgentShellCommand::for_args(a)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Write(a) => {
                let command = AgentShellCommand::for_args(a)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Account(args) => args.prepare(approval_notes),
            ShellCommand::Agent(args) => {
                let command = args.prepare()?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::As(args) => args.prepare(),
            ShellCommand::Background(args) => {
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::Cancel(args) => {
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::Snapshot(args) => {
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::New(args) => {
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::Solicit(args) => {
                args.validate()?;
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::Pause(args) => {
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::Pick(args) => {
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::Job(args) => args.prepare(),
            ShellCommand::Stream(args) => args.prepare(),
            ShellCommand::Count(args) => args.prepare(),
            ShellCommand::Hide(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Review(args) => args.prepare(),
            ShellCommand::Declassify(args) => {
                let cmd = AgentShellCommand::for_args(args)?;
                Ok((cmd, cmd.name.clone(), false))
            }
            ShellCommand::Disclose(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Safety(args) => {
                let command = args.prepare(rule_change)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Debug(args) => args.log.prepare(args),
            ShellCommand::Deny(args) => args.prepare(),
            ShellCommand::RequireReview(args) => args.prepare(),
            ShellCommand::Echo(args) => args.prepare(),
            ShellCommand::RunAs(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Error(args) => args.log.prepare(args),
            ShellCommand::Extend(args) => {
                let program = args.program()?;
                ShellRowOperation::Extend.validate(&program)?;
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), program.admit(executor)?))
            }
            ShellCommand::Call(args) => args.prepare(),
            ShellCommand::Field(args) => args.prepare(),
            ShellCommand::Flatten(args) => args.prepare(),
            ShellCommand::ForEach(args) => args.prepare(executor),
            ShellCommand::From(args) => args.prepare(),
            ShellCommand::Help(args) => args.prepare(),
            ShellCommand::If(args) => args.prepare(),
            ShellCommand::Info(args) => args.log.prepare(args),
            ShellCommand::Is(args) => args.prepare(),
            ShellCommand::Assert(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Last(args) => args.prepare(),
            ShellCommand::Limit(args) => args.prepare(),
            ShellCommand::Find(args) => args.prepare(),
            ShellCommand::Lines(args) => args.prepare(),
            ShellCommand::Chars(args) => args.prepare(),
            ShellCommand::Substring(args) => args.prepare(),
            ShellCommand::Map(args) => args.prepare(executor),
            ShellCommand::Mod(args) => {
                let command = args.events().prepare()?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Notebook(args) => {
                let command = args.prepare()?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Permit(args) => args.prepare(),
            ShellCommand::Request(args) => args.prepare(),
            ShellCommand::Reverse(args) => args.prepare(),
            ShellCommand::Select(args) => args.prepare(executor),
            ShellCommand::SetDiff(args) => args.prepare(),
            ShellCommand::Shape(_) => {
                bail!("shape must be resolved during pipeline planning");
            }
            ShellCommand::Sort(args) => args.prepare(),
            ShellCommand::Time(args) => args.prepare(),
            ShellCommand::ToolResult(args) => args.prepare(tool_results),
            ShellCommand::Trace(args) => args.log.prepare(args),
            ShellCommand::Try(args) => args.prepare(),
            ShellCommand::Ui(args) => {
                let command = args.prepare()?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::Unique(args) => args.prepare(),
            ShellCommand::Value(args) => args.prepare(),
            ShellCommand::Scope(args) => args.prepare(),
            ShellCommand::Variable(args) => args.prepare(executor),
            ShellCommand::Warn(args) => args.log.prepare(args),
            ShellCommand::Where(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((
                    command,
                    command.name.clone(),
                    !args.expression.is_empty() && args.program()?.admit(executor)?,
                ))
            }
            ShellCommand::WhereVariant(args) => args.prepare(),
        }
    }

    /// Invoke one command with the optional result of the previous command.
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        input: Option<CliOutput>,
        tool_results: Option<&ShellToolResults>,
        rule_store: &AgentApprovalStore,
        workspace: &mut ShellVariableAccess<'_>,
        children: ShellChildren,
    ) -> Result<CliOutput> {
        let variables = workspace.read();
        if let ShellChildren::Rows {
            operation,
            program,
            parallelism,
            read_only,
            ..
        } = children
        {
            return operation
                .invoke_scoped(
                    input,
                    &program,
                    executor,
                    variables,
                    None,
                    parallelism,
                    Some(rule_store),
                    read_only,
                )
                .await;
        }
        match self
            .command
            .ok_or_else(|| eyre::eyre!("missing shell command"))?
        {
            ShellCommand::Agent(args) => {
                Box::pin(args.invoke_in_workspace(executor, rule_store, variables)).await
            }
            ShellCommand::As(args) => args.invoke(input),
            ShellCommand::Background(_) => {
                input.ok_or_else(|| eyre::eyre!("background requires input"))
            }
            ShellCommand::Cancel(_) => crate::shell_stream::cancel(input, executor).await,
            ShellCommand::Snapshot(_) => crate::shell_stream::snapshot(input, executor).await,
            ShellCommand::New(_) => crate::shell_stream::new_items(input),
            ShellCommand::Pause(args) => {
                crate::pause_command::pause(args.message, executor, input).await
            }
            ShellCommand::Pick(args) => args.invoke(input, executor).await,
            ShellCommand::Solicit(args) => args.invoke(executor).await,
            ShellCommand::Job(args) => args.query().resolve(variables)?.invoke(executor).await,
            ShellCommand::Stream(args) => args.query().resolve(variables)?.invoke(executor).await,
            ShellCommand::Hide(_) => Ok(input
                .ok_or_else(|| eyre::eyre!("hide requires input"))?
                .with_disclosure(DisclosurePolicy::Hidden)),
            ShellCommand::Disclose(_) => Ok(input
                .ok_or_else(|| eyre::eyre!("disclose requires input"))?
                .declassified(match executor.caller() {
                    CallerPrincipal::Human => "user".to_owned(),
                    CallerPrincipal::AnonymousAgent => "anonymous agent".to_owned(),
                    CallerPrincipal::AgentChat { chat_id } => format!("agent chat {chat_id}"),
                    CallerPrincipal::NotebookCell {
                        notebook_id,
                        cell_id,
                        origin,
                        chat_id,
                    } => {
                        let actor = match (chat_id, origin) {
                            (Some(id), _) => format!("agent chat {id}"),
                            (_, ExecutionOrigin::User) => "user".to_owned(),
                            (_, ExecutionOrigin::Agent) => "anonymous agent".to_owned(),
                        };
                        format!("{actor} in notebook {notebook_id}, cell {cell_id}")
                    }
                })),
            ShellCommand::Safety(args) => {
                Box::pin(args.invoke_in_workspace(executor, rule_store, variables, children)).await
            }
            ShellCommand::Count(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Debug(args) => {
                args.log
                    .invoke(input, Level::DEBUG, executor.cancellation())
            }
            ShellCommand::Review(args) => args.invoke(executor, rule_store),
            ShellCommand::Declassify(_) => {
                bail!("declassify requires rule evaluation");
            }
            ShellCommand::RequireReview(_) => {
                bail!("require-review requires the rule-evaluation context");
            }
            ShellCommand::Deny(_) => {
                bail!("deny requires the rule-evaluation context");
            }
            ShellCommand::Echo(args) => args.invoke(input),
            ShellCommand::RunAs(_) => {
                bail!("run-as must be handled by the shell pipeline");
            }
            ShellCommand::Error(args) => {
                args.log
                    .invoke(input, Level::ERROR, executor.cancellation())
            }
            ShellCommand::Extend(_) => Err(eyre::eyre!("missing extension program")),
            ShellCommand::Call(args) => args.invoke(input),
            ShellCommand::Field(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Flatten(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::ForEach(args) => {
                let ShellChildren::Template { tokens, .. } = children else {
                    bail!("missing template");
                };
                args.invoke(input, tokens, executor, variables, rule_store)
                    .await
            }
            ShellCommand::From(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Help(args) => {
                let context = (executor.origin() == ExecutionOrigin::Agent).then(|| {
                    CloudTerrastodonShellContext::agent_chat(tool_results.is_some(), true)
                });
                args.invoke_in_context(context.as_ref(), executor.cancellation())
            }
            ShellCommand::If(_) => {
                bail!("conditional requires a prepared plan");
            }
            ShellCommand::Info(args) => {
                args.log.invoke(input, Level::INFO, executor.cancellation())
            }
            ShellCommand::Is(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Assert(args) => args.invoke(input),
            ShellCommand::Last(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Limit(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Find(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Lines(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Chars(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Repo(a) => a.invoke(rule_store.repos()),
            ShellCommand::Ui(args) => {
                Box::pin(args.invoke_with_origin(executor.origin(), executor.cancellation())).await
            }
            ShellCommand::Path(a) => a.join().invoke(input),
            ShellCommand::Tutor(a) => Ok(a.invoke()),
            ShellCommand::Files(_) => {
                bail!("Missing authorized directory target");
            }
            ShellCommand::Open(_) => {
                bail!("Missing authorized file target");
            }
            ShellCommand::Read(a) => a.invoke(input, executor),
            ShellCommand::Write(a) => a.invoke(input, executor),
            ShellCommand::Substring(args) => args.invoke_with_executor(input, executor),
            ShellCommand::Map(args) => args.selection.invoke(input, executor.cancellation()),
            ShellCommand::Mod(args) => args.into_events().invoke(executor).await,
            ShellCommand::Notebook(args) => {
                args.invoke_with_store(executor, rule_store, workspace.reborrow())
                    .await
            }
            ShellCommand::Permit(_) => {
                bail!("permit requires the rule-evaluation context");
            }
            ShellCommand::Request(_) => {
                bail!("request requires the rule-evaluation context");
            }
            ShellCommand::Reverse(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Select(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::SetDiff(args) => args.invoke(input, variables, executor.cancellation()),
            ShellCommand::Shape(_) => {
                bail!("shape must be resolved during pipeline planning");
            }
            ShellCommand::Sort(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Time(args) => args.invoke(),
            ShellCommand::ToolResult(args) => args.invoke(tool_results),
            ShellCommand::Trace(args) => {
                args.log
                    .invoke(input, Level::TRACE, executor.cancellation())
            }
            ShellCommand::Unique(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Try(_) => ResultProjection::Try.invoke(input, executor.cancellation()),
            ShellCommand::Value(args) => args.invoke(),
            ShellCommand::Scope(args) => args.invoke(workspace),
            ShellCommand::Variable(args) => args.invoke(input, workspace),
            ShellCommand::Warn(args) => {
                args.log.invoke(input, Level::WARN, executor.cancellation())
            }
            ShellCommand::Account(args) => args.invoke(executor).await,
            ShellCommand::Where(args) if args.expression.is_empty() => {
                ResultProjection::Healthy.invoke(input, executor.cancellation())
            }
            ShellCommand::Where(_) => Err(eyre::eyre!("missing predicate program")),
            ShellCommand::WhereVariant(args) => args.invoke_in(input, executor, variables).await,
        }
    }

    /// Invoke one pure or rule-local command inside the isolated rule-evaluation subshell.
    pub(crate) fn invoke_in_rule_evaluation<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
        input: Option<CliOutput>,
        variables: &'a mut ShellVariables,
        rule_eval: &'a RuleEvaluationContext,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let cancellation = executor.cancellation();
            match self
                .command
                .as_ref()
                .ok_or_else(|| eyre::eyre!("missing shell command"))?
            {
                ShellCommand::Request(args) => Ok(args.clone().invoke_in_rule_context(rule_eval)),
                ShellCommand::Declassify(args) => args.invoke(rule_eval),
                ShellCommand::Permit(args)
                    if crate::disclose_command::DiscloseCommand::phase(
                        rule_eval.request.operation(),
                    ) == crate::RulePhase::Admission =>
                {
                    args.clone().invoke_in_rule_context(rule_eval)
                }
                ShellCommand::Permit(_) => Ok(CliOutput::none()),
                ShellCommand::Review(_) => {
                    bail!("Review cannot run in rules");
                }
                ShellCommand::RequireReview(args) => args.invoke_in_rule_context(rule_eval),
                ShellCommand::Deny(args) => args.clone().invoke_in_rule_context(rule_eval),
                ShellCommand::If(args) => {
                    let condition = args.parse_cached_condition()?;
                    let condition_output = condition
                        .invoke_in_rule_evaluation_with_executor(
                            executor,
                            input.as_ref().map(CliOutput::clone_value),
                            variables,
                            rule_eval,
                        )
                        .await?;
                    if rule_eval.has_decision() {
                        return Ok(condition_output);
                    }
                    let chosen = if IfCommand::is_truthy(&condition_output)? {
                        args.parse_cached_then_branch()?
                    } else {
                        args.parse_cached_else_branch()?
                    };
                    match chosen {
                        Some(branch) => {
                            branch
                                .invoke_in_rule_evaluation_with_executor(
                                    executor, input, variables, rule_eval,
                                )
                                .await
                        }
                        None => Ok(input.unwrap_or_else(CliOutput::none)),
                    }
                }
                ShellCommand::Variable(args) => args
                    .clone()
                    .invoke(input, &mut ShellVariableAccess::Writable(variables)),
                ShellCommand::As(args) => args.clone().invoke(input),
                ShellCommand::Count(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Echo(args) => args.clone().invoke(input),
                ShellCommand::Extend(args) => {
                    ShellRowOperation::Extend
                        .invoke(input, args.program()?, executor, Some(variables), None)
                        .await
                }
                ShellCommand::Call(args) => args.invoke(input),
                ShellCommand::Field(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Flatten(args) => args.clone().invoke(input, cancellation),
                ShellCommand::From(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Help(args) => args.clone().invoke_in_context(
                    Some(&CloudTerrastodonShellContext::rule_evaluation()),
                    cancellation,
                ),
                ShellCommand::Is(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Last(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Limit(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Find(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Lines(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Chars(args) => args.invoke(input, cancellation),
                ShellCommand::Path(a) => a.join().invoke(input),
                ShellCommand::Tutor(a) => Ok(a.invoke()),
                ShellCommand::Substring(args) => args.invoke(input, cancellation),
                ShellCommand::Map(args) => {
                    args.clone().invoke(input, executor, Some(variables)).await
                }
                ShellCommand::Reverse(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Select(args) => {
                    args.clone()
                        .invoke_in(input, executor, Some(variables), ShellRowOperation::Map)
                        .await
                }
                ShellCommand::Sort(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Unique(args) => args.clone().invoke(input, cancellation),
                ShellCommand::Try(_) => ResultProjection::Try.invoke(input, cancellation),
                ShellCommand::Value(args) => args.clone().invoke(),
                ShellCommand::Where(args) if args.expression.is_empty() => {
                    ResultProjection::Healthy.invoke(input, cancellation)
                }
                ShellCommand::Where(args) => {
                    ShellRowOperation::Filter
                        .invoke(input, args.program()?, executor, Some(variables), None)
                        .await
                }
                ShellCommand::WhereVariant(args) => {
                    args.clone()
                        .invoke_in_rule_evaluation(executor, input, variables, rule_eval)
                        .await
                }
                ShellCommand::Shape(_) => {
                    bail!("shape must be resolved during pipeline planning");
                }
                ShellCommand::Account(_)
                | ShellCommand::Assert(_)
                | ShellCommand::RunAs(_)
                | ShellCommand::Repo(_)
                | ShellCommand::Ui(_)
                | ShellCommand::Files(_)
                | ShellCommand::Open(_)
                | ShellCommand::Read(_)
                | ShellCommand::Write(_)
                | ShellCommand::Safety(_)
                | ShellCommand::Disclose(_)
                | ShellCommand::Hide(_)
                | ShellCommand::Background(_)
                | ShellCommand::Cancel(_)
                | ShellCommand::Snapshot(_)
                | ShellCommand::New(_)
                | ShellCommand::Pause(_)
                | ShellCommand::Pick(_)
                | ShellCommand::Solicit(_)
                | ShellCommand::Job(_)
                | ShellCommand::Stream(_)
                | ShellCommand::Agent(_)
                | ShellCommand::Debug(_)
                | ShellCommand::Error(_)
                | ShellCommand::ForEach(_)
                | ShellCommand::Info(_)
                | ShellCommand::Mod(_)
                | ShellCommand::Notebook(_)
                | ShellCommand::Scope(_)
                | ShellCommand::SetDiff(_)
                | ShellCommand::Time(_)
                | ShellCommand::ToolResult(_)
                | ShellCommand::Trace(_)
                | ShellCommand::Warn(_) => {
                    bail!("this shell command is unavailable in the rule-evaluation context");
                }
            }
        })
    }
}

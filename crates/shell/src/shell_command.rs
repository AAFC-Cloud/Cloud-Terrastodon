use crate::AccountCommand;
use crate::AgentApprovalStore;
use crate::AgentArgs;
use crate::AgentCommandRule;
use crate::AgentShellCommand;
use crate::EchoCommand;
use crate::HelpCommand;
use crate::ShellToolResults;
use crate::TimeCommand;
use crate::as_command::AsCommand;
use crate::count_command::CountCommand;
use crate::debug_command::DebugCommand;
use crate::error_command::ErrorCommand;
use crate::extend_command::ExtendCommand;
use crate::field_command::FieldCommand;
use crate::flatten_command::FlattenCommand;
use crate::for_each_command::ForEachCommand;
use crate::from_command::FromCommand;
use crate::info_command::InfoCommand;
use crate::is_command::IsCommand;
use crate::last_command::LastCommand;
use crate::limit_command::LimitCommand;
use crate::lines_command::LinesCommand;
use crate::map_command::MapCommand;
use crate::reverse_command::ReverseCommand;
use crate::select_command::SelectCommand;
use crate::set_diff_command::SetDiffCommand;
use crate::shape_command::ShapeCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_variable_access::ShellVariableAccess;
use crate::sort_command::SortCommand;
use crate::tool_result_command::ToolResultCommand;
use crate::trace_command::TraceCommand;
use crate::unique_command::UniqueCommand;
use crate::value_command::ValueCommand;
use crate::variable_command::VariableCommand;
use crate::warn_command::WarnCommand;
use crate::where_command::WhereCommand;
use crate::where_variant_command::WhereVariantCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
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
    /// Inspect and sign in to Cloud Terrastodon accounts.
    Account(AccountCommand),
    /// Manage Agent Chat threads and command approval rules.
    Agent(AgentArgs),
    /// Choose how to display the previous result.
    #[facet(figue::alias = "to", figue::alias = "into", figue::alias = "format")]
    As(AsCommand),
    /// Count the rows in the previous command's output.
    Count(CountCommand),
    /// Emit a debug log and keep the previous result.
    Debug(DebugCommand),
    /// Return the supplied text, or pass through the previous result when no text is given.
    Echo(EchoCommand),
    /// Emit an error log and keep the previous result.
    Error(ErrorCommand),
    /// Add or replace fields on each input record.
    Extend(ExtendCommand),
    /// Extract a field by its reference name.
    Field(FieldCommand),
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
    /// Emit an informational log and keep the previous result.
    Info(InfoCommand),
    /// Compare the previous result with a JSON value.
    Is(IsCommand),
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
    /// Return the current date and time.
    #[facet(figue::alias = "date")]
    Time(TimeCommand),
    /// Access saved results in the current chat thread.
    ToolResult(ToolResultCommand),
    /// Emit a trace log and keep the previous result.
    Trace(TraceCommand),
    /// Keep the first occurrence of each distinct row.
    #[facet(figue::alias = "distinct")]
    Unique(UniqueCommand),
    /// Use a JSON literal as pipeline input.
    Value(ValueCommand),
    /// Access values from a shell workspace.
    #[facet(figue::alias = "var")]
    Variable(VariableCommand),
    /// Emit a warning log and keep the previous result.
    Warn(WarnCommand),
    /// Keep rows that satisfy a boolean expression.
    Where(WhereCommand),
    /// Extract the payload of matching enum variants in an input list.
    WhereVariant(WhereVariantCommand),
}

impl ShellCommand {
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
    pub(crate) fn static_source_shape(&mut self) -> Option<ShellPipelineShape> {
        match self.command.as_mut()? {
            ShellCommand::Account(args) => args.static_source_shape(),
            ShellCommand::Agent(args) => args.static_source_shape(),
            ShellCommand::Echo(args) => Some(args.static_source_shape()),
            ShellCommand::Help(args) => args.static_output_shape(),
            ShellCommand::Time(args) => Some(args.static_source_shape()),
            _ => None,
        }
    }

    pub(crate) async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        approval_notes: &mut Vec<&'static str>,
        rule_change: &mut Option<AgentCommandRule>,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        match self
            .command
            .as_mut()
            .ok_or_else(|| eyre::eyre!("missing shell command"))?
        {
            ShellCommand::Account(args) => args.prepare(approval_notes),
            ShellCommand::Agent(args) => {
                let command = args.prepare(rule_change)?;
                Ok((command, command.name.clone(), false))
            }
            ShellCommand::As(args) => args.prepare(),
            ShellCommand::Count(args) => args.prepare(),
            ShellCommand::Debug(args) => args.log.prepare(args),
            ShellCommand::Echo(args) => args.prepare(),
            ShellCommand::Error(args) => args.log.prepare(args),
            ShellCommand::Extend(args) => {
                let program = args.program()?;
                ShellRowOperation::Extend.validate(&program)?;
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), program.admit(executor)?))
            }
            ShellCommand::Field(args) => args.prepare(),
            ShellCommand::Flatten(args) => args.prepare(),
            ShellCommand::ForEach(args) => args.prepare(executor),
            ShellCommand::From(args) => args.prepare(),
            ShellCommand::Help(args) => args.prepare(),
            ShellCommand::Info(args) => args.log.prepare(args),
            ShellCommand::Is(args) => args.prepare(),
            ShellCommand::Last(args) => args.prepare(),
            ShellCommand::Limit(args) => args.prepare(),
            ShellCommand::Lines(args) => args.prepare(),
            ShellCommand::Map(args) => args.prepare(executor),
            ShellCommand::Reverse(args) => args.prepare(),
            ShellCommand::Select(args) => args.prepare(executor),
            ShellCommand::SetDiff(args) => args.prepare(),
            ShellCommand::Shape(_) => {
                eyre::bail!("shape must be resolved during pipeline planning");
            }
            ShellCommand::Sort(args) => args.prepare(),
            ShellCommand::Time(args) => args.prepare(),
            ShellCommand::ToolResult(args) => args.prepare(tool_results),
            ShellCommand::Trace(args) => args.log.prepare(args),
            ShellCommand::Unique(args) => args.prepare(),
            ShellCommand::Value(args) => args.prepare(),
            ShellCommand::Variable(args) => args.prepare(executor),
            ShellCommand::Warn(args) => args.log.prepare(args),
            ShellCommand::Where(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((
                    command,
                    command.name.clone(),
                    args.program()?.admit(executor)?,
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
    ) -> Result<CliOutput> {
        let variables = workspace.read();
        match self
            .command
            .ok_or_else(|| eyre::eyre!("missing shell command"))?
        {
            ShellCommand::Agent(args) => {
                args.invoke_with_store(executor.cancellation(), rule_store, executor.origin())
            }
            ShellCommand::As(args) => args.invoke(input),
            ShellCommand::Count(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Debug(args) => {
                args.log
                    .invoke(input, Level::DEBUG, executor.cancellation())
            }
            ShellCommand::Echo(args) => args.invoke(input),
            ShellCommand::Error(args) => {
                args.log
                    .invoke(input, Level::ERROR, executor.cancellation())
            }
            ShellCommand::Extend(args) => {
                ShellRowOperation::Extend
                    .invoke(input, args.program()?, executor, variables, None)
                    .await
            }
            ShellCommand::Field(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Flatten(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::ForEach(args) => args.invoke(input, executor, variables).await,
            ShellCommand::From(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Help(args) => args.invoke(executor.cancellation()),
            ShellCommand::Info(args) => {
                args.log.invoke(input, Level::INFO, executor.cancellation())
            }
            ShellCommand::Is(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Last(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Limit(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Lines(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Map(args) => args.invoke(input, executor, variables).await,
            ShellCommand::Reverse(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Select(args) => {
                args.invoke_in(input, executor, variables, ShellRowOperation::Map)
                    .await
            }
            ShellCommand::SetDiff(args) => args.invoke(input, variables, executor.cancellation()),
            ShellCommand::Shape(_) => {
                eyre::bail!("shape must be resolved during pipeline planning");
            }
            ShellCommand::Sort(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Time(args) => args.invoke(),
            ShellCommand::ToolResult(args) => args.invoke(tool_results),
            ShellCommand::Trace(args) => {
                args.log
                    .invoke(input, Level::TRACE, executor.cancellation())
            }
            ShellCommand::Unique(args) => args.invoke(input, executor.cancellation()),
            ShellCommand::Value(args) => args.invoke(),
            ShellCommand::Variable(args) => args.invoke(input, workspace),
            ShellCommand::Warn(args) => {
                args.log.invoke(input, Level::WARN, executor.cancellation())
            }
            ShellCommand::Account(args) => args.invoke(executor).await,
            ShellCommand::Where(args) => {
                ShellRowOperation::Filter
                    .invoke(input, args.program()?, executor, variables, None)
                    .await
            }
            ShellCommand::WhereVariant(args) => args.invoke(input, executor.cancellation()),
        }
    }
}

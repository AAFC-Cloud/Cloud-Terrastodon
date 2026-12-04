use crate::AgentApprovalStore;
use crate::AgentArgs;
use crate::AgentCommandRule;
use crate::AgentShellCommand;
use crate::ShellToolResults;
use crate::StandaloneShellAccountArgs;
use crate::StandaloneShellEchoArgs;
use crate::StandaloneShellHelpArgs;
use crate::StandaloneShellTimeArgs;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_variable_access::ShellVariableAccess;
use crate::standalone_shell_as_cli::StandaloneShellAsArgs;
use crate::standalone_shell_count_cli::StandaloneShellCountArgs;
use crate::standalone_shell_debug_cli::StandaloneShellDebugArgs;
use crate::standalone_shell_error_cli::StandaloneShellErrorArgs;
use crate::standalone_shell_extend_cli::StandaloneShellExtendArgs;
use crate::standalone_shell_field_cli::StandaloneShellFieldArgs;
use crate::standalone_shell_flatten_cli::StandaloneShellFlattenArgs;
use crate::standalone_shell_for_each_cli::StandaloneShellForEachArgs;
use crate::standalone_shell_from_cli::StandaloneShellFromArgs;
use crate::standalone_shell_info_cli::StandaloneShellInfoArgs;
use crate::standalone_shell_is_cli::StandaloneShellIsArgs;
use crate::standalone_shell_last_cli::StandaloneShellLastArgs;
use crate::standalone_shell_limit_cli::StandaloneShellLimitArgs;
use crate::standalone_shell_lines_cli::StandaloneShellLinesArgs;
use crate::standalone_shell_map_cli::StandaloneShellMapArgs;
use crate::standalone_shell_reverse_cli::StandaloneShellReverseArgs;
use crate::standalone_shell_select_cli::StandaloneShellSelectArgs;
use crate::standalone_shell_set_diff_cli::StandaloneShellSetDiffArgs;
use crate::standalone_shell_shape_cli::StandaloneShellShapeArgs;
use crate::standalone_shell_sort_cli::StandaloneShellSortArgs;
use crate::standalone_shell_tool_result_cli::StandaloneShellToolResultArgs;
use crate::standalone_shell_trace_cli::StandaloneShellTraceArgs;
use crate::standalone_shell_unique_cli::StandaloneShellUniqueArgs;
use crate::standalone_shell_value_cli::StandaloneShellValueArgs;
use crate::standalone_shell_variable_cli::StandaloneShellVariableArgs;
use crate::standalone_shell_warn_cli::StandaloneShellWarnArgs;
use crate::standalone_shell_where_cli::StandaloneShellWhereArgs;
use crate::standalone_shell_where_variant_cli::StandaloneShellWhereVariantArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_cli::AzureArgs;
use cloud_terrastodon_azure_cli::AzureShellIdentity;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use tracing::Level;

/// Arguments for one command in the standalone Cloud Terrastodon shell.
#[derive(Facet)]
pub struct CloudTerrastodonStandaloneShellArgs {
    #[facet(figue::subcommand)]
    pub command: CloudTerrastodonStandaloneShellCommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum CloudTerrastodonStandaloneShellCommand {
    /// Inspect and sign in to Cloud Terrastodon accounts.
    Account(StandaloneShellAccountArgs),
    /// Manage Agent Chat threads and command approval rules.
    Agent(AgentArgs),
    /// Choose how to display the previous result.
    #[facet(figue::alias = "to", figue::alias = "into", figue::alias = "format")]
    As(StandaloneShellAsArgs),
    /// Parse an Azure command using the Cloud Terrastodon Azure CLI schema.
    #[facet(figue::alias = "az")]
    Azure(AzureArgs),
    /// Count the rows in the previous command's output.
    Count(StandaloneShellCountArgs),
    /// Emit a debug log and keep the previous result.
    Debug(StandaloneShellDebugArgs),
    /// Return the supplied text, or pass through the previous result when no text is given.
    Echo(StandaloneShellEchoArgs),
    /// Emit an error log and keep the previous result.
    Error(StandaloneShellErrorArgs),
    /// Add or replace fields on each input record.
    Extend(StandaloneShellExtendArgs),
    /// Extract a field by its reference name.
    Field(StandaloneShellFieldArgs),
    /// Flatten a nested list or unwrap its only element.
    #[facet(figue::alias = "flat")]
    Flatten(StandaloneShellFlattenArgs),
    /// Run a read-only expression for each scalar in the input.
    #[facet(figue::alias = "foreach")]
    ForEach(StandaloneShellForEachArgs),
    /// Convert text from another format, such as HTML.
    From(StandaloneShellFromArgs),
    /// Show available commands, their arguments, or a short list of command paths.
    Help(StandaloneShellHelpArgs),
    /// Emit an informational log and keep the previous result.
    Info(StandaloneShellInfoArgs),
    /// Compare the previous result with a JSON value.
    Is(StandaloneShellIsArgs),
    /// Take the last N rows in their original order, defaulting to one.
    #[facet(figue::alias = "tail")]
    Last(StandaloneShellLastArgs),
    /// Take the first N rows of the previous command's output.
    #[facet(
        figue::alias = "top",
        figue::alias = "first",
        figue::alias = "take",
        figue::alias = "head"
    )]
    Limit(StandaloneShellLimitArgs),
    /// Split text into nonblank lines.
    Lines(StandaloneShellLinesArgs),
    /// Associate each input item with the result of a braced expression, or select fields by name.
    Map(StandaloneShellMapArgs),
    /// Reverse the order of the previous command's rows.
    #[facet(figue::alias = "rev")]
    Reverse(StandaloneShellReverseArgs),
    /// Select fields, filter text, or evaluate a braced expression on each input row.
    #[facet(figue::alias = "project", figue::alias = "get")]
    Select(StandaloneShellSelectArgs),
    /// Compare the input collection with a stored baseline.
    SetDiff(StandaloneShellSetDiffArgs),
    /// Describe the previous output's Facet field types up to the given depth.
    #[facet(figue::alias = "describe")]
    Shape(StandaloneShellShapeArgs),
    /// Sort scalar rows or order records by a field.
    #[facet(figue::alias = "by")]
    Sort(StandaloneShellSortArgs),
    /// Return the current date and time.
    #[facet(figue::alias = "date")]
    Time(StandaloneShellTimeArgs),
    /// Access saved results in the current chat thread.
    ToolResult(StandaloneShellToolResultArgs),
    /// Emit a trace log and keep the previous result.
    Trace(StandaloneShellTraceArgs),
    /// Keep the first occurrence of each distinct row.
    #[facet(figue::alias = "distinct")]
    Unique(StandaloneShellUniqueArgs),
    /// Use a JSON literal as pipeline input.
    Value(StandaloneShellValueArgs),
    /// Access values from a shell workspace.
    #[facet(figue::alias = "var")]
    Variable(StandaloneShellVariableArgs),
    /// Emit a warning log and keep the previous result.
    Warn(StandaloneShellWarnArgs),
    /// Keep rows that satisfy a boolean expression.
    Where(StandaloneShellWhereArgs),
    /// Extract the payload of matching enum variants in an input list.
    WhereVariant(StandaloneShellWhereVariantArgs),
}

impl CloudTerrastodonStandaloneShellCommand {
    // Figue normalizes punctuation-only names to empty strings.
    pub(crate) const SYMBOL_ALIASES: [(&str, &str); 2] = [("%", "map"), ("?", "where")];

    pub(crate) fn normalize_symbol(name: &str) -> &str {
        Self::SYMBOL_ALIASES
            .iter()
            .find_map(|&(alias, canonical)| (name == alias).then_some(canonical))
            .unwrap_or(name)
    }
}

impl CloudTerrastodonStandaloneShellArgs {
    /// The source schema is available without opening any account or service state.
    pub(crate) fn static_source_shape(&mut self) -> Option<ShellPipelineShape> {
        match &mut self.command {
            CloudTerrastodonStandaloneShellCommand::Account(args) => args.static_source_shape(),
            CloudTerrastodonStandaloneShellCommand::Agent(args) => args.static_source_shape(),
            CloudTerrastodonStandaloneShellCommand::Azure(args) => Some(
                ShellPipelineShape::reflected(args.shell_command().ok()?.output_shape()),
            ),
            CloudTerrastodonStandaloneShellCommand::Echo(args) => Some(args.static_source_shape()),
            CloudTerrastodonStandaloneShellCommand::Help(args) => args.static_output_shape(),
            CloudTerrastodonStandaloneShellCommand::Time(args) => Some(args.static_source_shape()),
            _ => None,
        }
    }

    pub(crate) async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        approval_notes: &mut Vec<&'static str>,
        rule_change: &mut Option<AgentCommandRule>,
        identity: &mut Option<AzureShellIdentity>,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        match &mut self.command {
            CloudTerrastodonStandaloneShellCommand::Account(args) => args.prepare(approval_notes),
            CloudTerrastodonStandaloneShellCommand::Agent(args) => {
                let command = args.prepare(rule_change)?;
                Ok((command, command.name.clone(), false))
            }
            CloudTerrastodonStandaloneShellCommand::As(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Azure(args) => {
                Self::prepare_azure(args, executor, identity).await
            }
            CloudTerrastodonStandaloneShellCommand::Count(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Debug(args) => args.log.prepare(args),
            CloudTerrastodonStandaloneShellCommand::Echo(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Error(args) => args.log.prepare(args),
            CloudTerrastodonStandaloneShellCommand::Extend(args) => {
                let program = args.program()?;
                ShellRowOperation::Extend.validate(&program)?;
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), program.admit(executor)?))
            }
            CloudTerrastodonStandaloneShellCommand::Field(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Flatten(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::ForEach(args) => args.prepare(executor),
            CloudTerrastodonStandaloneShellCommand::From(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Help(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Info(args) => args.log.prepare(args),
            CloudTerrastodonStandaloneShellCommand::Is(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Last(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Limit(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Lines(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Map(args) => args.prepare(executor),
            CloudTerrastodonStandaloneShellCommand::Reverse(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Select(args) => args.prepare(executor),
            CloudTerrastodonStandaloneShellCommand::SetDiff(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Shape(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Sort(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Time(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::ToolResult(args) => args.prepare(tool_results),
            CloudTerrastodonStandaloneShellCommand::Trace(args) => args.log.prepare(args),
            CloudTerrastodonStandaloneShellCommand::Unique(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Value(args) => args.prepare(),
            CloudTerrastodonStandaloneShellCommand::Variable(args) => args.prepare(executor),
            CloudTerrastodonStandaloneShellCommand::Warn(args) => args.log.prepare(args),
            CloudTerrastodonStandaloneShellCommand::Where(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((
                    command,
                    command.name.clone(),
                    args.program()?.admit(executor)?,
                ))
            }
            CloudTerrastodonStandaloneShellCommand::WhereVariant(args) => args.prepare(),
        }
    }

    async fn prepare_azure(
        args: &mut AzureArgs,
        executor: &CloudTerrastodonExecutor,
        identity: &mut Option<AzureShellIdentity>,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        let leaf = args.shell_command()?;
        let command = AgentShellCommand::for_shape(leaf.argument_shape())?;
        *identity = leaf.prepare(executor).await?;
        let Some(authentication) = identity.as_ref() else {
            return Ok((command, command.name.clone(), false));
        };
        let summary = format!("{} {authentication}", command.name);
        Ok((command, summary, true))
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
        match self.command {
            CloudTerrastodonStandaloneShellCommand::Agent(args) => {
                args.invoke_with_store(executor.cancellation(), rule_store, executor.origin())
            }
            CloudTerrastodonStandaloneShellCommand::As(args) => args.invoke(input),
            CloudTerrastodonStandaloneShellCommand::Count(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Debug(args) => {
                args.log.invoke(input, Level::DEBUG)
            }
            CloudTerrastodonStandaloneShellCommand::Echo(args) => args.invoke(input),
            CloudTerrastodonStandaloneShellCommand::Error(args) => {
                args.log.invoke(input, Level::ERROR)
            }
            CloudTerrastodonStandaloneShellCommand::Extend(args) => {
                ShellRowOperation::Extend
                    .invoke(input, args.program()?, executor, variables, None)
                    .await
            }
            CloudTerrastodonStandaloneShellCommand::Field(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Flatten(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::ForEach(args) => {
                args.invoke(input, executor, variables).await
            }
            CloudTerrastodonStandaloneShellCommand::From(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Help(args) => {
                args.invoke(executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Info(args) => {
                args.log.invoke(input, Level::INFO)
            }
            CloudTerrastodonStandaloneShellCommand::Is(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Last(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Limit(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Lines(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Map(args) => {
                args.invoke(input, executor, variables).await
            }
            CloudTerrastodonStandaloneShellCommand::Reverse(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Select(args) => {
                args.invoke_in(input, executor, variables, ShellRowOperation::Map)
                    .await
            }
            CloudTerrastodonStandaloneShellCommand::SetDiff(args) => {
                args.invoke(input, variables, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Shape(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Sort(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Time(args) => args.invoke(),
            CloudTerrastodonStandaloneShellCommand::ToolResult(args) => args.invoke(tool_results),
            CloudTerrastodonStandaloneShellCommand::Trace(args) => {
                args.log.invoke(input, Level::TRACE)
            }
            CloudTerrastodonStandaloneShellCommand::Unique(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Value(args) => args.invoke(),
            CloudTerrastodonStandaloneShellCommand::Variable(args) => args.invoke(input, workspace),
            CloudTerrastodonStandaloneShellCommand::Warn(args) => {
                args.log.invoke(input, Level::WARN)
            }
            CloudTerrastodonStandaloneShellCommand::Account(args) => args.invoke(executor).await,
            CloudTerrastodonStandaloneShellCommand::Azure(mut args) => {
                drop(input);
                args.shell_command()?.invoke(executor).await
            }
            CloudTerrastodonStandaloneShellCommand::Where(args) => {
                ShellRowOperation::Filter
                    .invoke(input, args.program()?, executor, variables, None)
                    .await
            }
            CloudTerrastodonStandaloneShellCommand::WhereVariant(args) => {
                args.invoke(input, executor.cancellation())
            }
        }
    }
}

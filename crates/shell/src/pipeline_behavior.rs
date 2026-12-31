use crate::SelectCommand;
use crate::ShellCommand;
use crate::pipeline_forward::PipelineForward;
use crate::shell_stage_command::ShellStageCommand;
use crate::variable_command::VariableSubcommand;
use cloud_terrastodon_execution::ProvenanceSource;
use cloud_terrastodon_execution::ValueProvenance;

/// What an invocation does to its operand, independent of whether that
/// operand is already materialized. The match is exhaustive so adding a
/// shell command requires choosing its behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PipelineBehavior<'a> {
    Forward(PipelineForward<'a>),
    Load(&'a str),
    Replace,
    Bind,
    StreamInput,
    Call,
    Scope,
    Branch,
    Snapshot,
    Cancel,
    FileRead,
    FileWrite { truncate: bool },
    MapRows,
    Project(&'a str),
    FilterRows,
    Filter,
    Count,
    Disclose,
    Inspect,
    Invoke,
}

impl<'a> PipelineBehavior<'a> {
    pub(crate) fn of(command: &'a ShellStageCommand, present: bool) -> Self {
        if command.accepts_stream_input() {
            return Self::StreamInput;
        }
        if command.needs_pipeline_input() || matches!(command, ShellStageCommand::Foreign(_)) {
            return Self::Bind;
        }
        let Some(shell) = command.shell_command() else {
            return if command.admits_operation_at_dispatch() {
                Self::Bind
            } else {
                Self::Invoke
            };
        };
        Self::shell(shell, present)
    }

    pub(crate) fn shell(command: &'a ShellCommand, present: bool) -> Self {
        use ShellCommand as Cmd;
        match command {
            Cmd::RunAs(_) => Self::Scope,
            Cmd::Hide(_) => Self::Forward(PipelineForward::Hide),
            Cmd::Echo(args) if args.text.is_empty() && present => {
                Self::Forward(PipelineForward::Identity)
            }
            Cmd::Echo(_) => Self::Replace,
            Cmd::Variable(var) => match &var.command {
                VariableSubcommand::Set(args) if args.json.is_none() => {
                    Self::Forward(PipelineForward::Store(&args.name))
                }
                VariableSubcommand::Set(_) | VariableSubcommand::Unset(_) => Self::Replace,
                VariableSubcommand::Show(args) => Self::Load(&args.name),
            },
            Cmd::If(_) => Self::Branch,
            Cmd::Snapshot(_) => Self::Snapshot,
            Cmd::Cancel(_) => Self::Cancel,
            Cmd::Write(args) => Self::FileWrite {
                truncate: args.truncate,
            },
            Cmd::Read(_) | Cmd::Substring(_) => Self::FileRead,
            Cmd::Select(args) if args.is_list_selector() => Self::Filter,
            Cmd::Map(args) if args.selection.is_list_selector() => Self::Filter,
            Cmd::Select(args) if args.each.is_none() => match args.fields.as_slice() {
                [field]
                    if !field.trim().is_empty()
                        && !field.contains(',')
                        && SelectCommand::indexed_field(field.trim()).is_none() =>
                {
                    Self::Project(field.trim())
                }
                _ => Self::FilterRows,
            },
            Cmd::New(_) | Cmd::Map(_) | Cmd::Select(_) | Cmd::Try(_) | Cmd::Limit(_) => {
                Self::MapRows
            }
            Cmd::Where(_) | Cmd::WhereVariant(_) | Cmd::Find(_) => Self::FilterRows,
            // A function can turn any nested input into a scalar or a new
            // collection. Preserve restrictions on both contents and length.
            Cmd::Call(_) => Self::Call,
            Cmd::Field(_)
            | Cmd::Chars(_)
            | Cmd::Lines(_)
            | Cmd::Flatten(_)
            | Cmd::From(_)
            | Cmd::Unique(_)
            | Cmd::SetDiff(_) => Self::Filter,
            Cmd::Count(_) => Self::Count,
            Cmd::Disclose(_) => Self::Disclose,
            Cmd::Shape(_) => Self::Inspect,
            Cmd::Job(_) | Cmd::Stream(_) => Self::Bind,
            Cmd::Account(_)
            | Cmd::Agent(_)
            | Cmd::As(_)
            | Cmd::Safety(_)
            | Cmd::Background(_)
            | Cmd::Debug(_)
            | Cmd::Declassify(_)
            | Cmd::Deny(_)
            | Cmd::RequireReview(_)
            | Cmd::Error(_)
            | Cmd::Extend(_)
            | Cmd::ForEach(_)
            | Cmd::Help(_)
            | Cmd::Info(_)
            | Cmd::Is(_)
            | Cmd::Assert(_)
            | Cmd::Last(_)
            | Cmd::Mod(_)
            | Cmd::Notebook(_)
            | Cmd::Files(_)
            | Cmd::Open(_)
            | Cmd::Path(_)
            | Cmd::Pause(_)
            | Cmd::Pick(_)
            | Cmd::Solicit(_)
            | Cmd::Permit(_)
            | Cmd::Repo(_)
            | Cmd::Request(_)
            | Cmd::Reverse(_)
            | Cmd::Review(_)
            | Cmd::Scope(_)
            | Cmd::Sort(_)
            | Cmd::Time(_)
            | Cmd::ToolResult(_)
            | Cmd::Trace(_)
            | Cmd::Tutor(_)
            | Cmd::Ui(_)
            | Cmd::Value(_)
            | Cmd::Warn(_) => Self::Invoke,
        }
    }

    pub(crate) fn filter(self) -> bool {
        matches!(self, Self::Call | Self::Filter | Self::FilterRows)
    }

    pub(crate) fn provenance(self, input: ValueProvenance) -> ValueProvenance {
        if self.filter() && input.has_hidden_content() {
            input.mark_hidden().mark_predicate_tainted()
        } else if let Self::Project(field) = self {
            // Source joins deduplicate identical entries. Retain the full path
            // so selecting the same field twice cannot mimic a single projection.
            let previous = input.sources.iter().rev().find_map(|source| match source {
                ProvenanceSource::Projection { path } => Some(path),
                _ => None,
            });
            let path =
                previous.map_or_else(|| field.to_owned(), |parent| format!("{parent}.{field}"));
            input.with_source(ProvenanceSource::Projection { path })
        } else if let Self::Forward(action) = self {
            action.provenance(input)
        } else {
            input
        }
    }
}

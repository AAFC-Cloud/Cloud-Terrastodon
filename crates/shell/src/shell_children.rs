use crate::CloudTerrastodonShellExpression as Expression;
use crate::PlannedRows;
use crate::ShellCommand;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_token::ShellToken;
use eyre::Result;
use std::num::NonZeroUsize;
use std::sync::Arc;

/// Executable edges of one parsed invocation. Only syntax owned by a command
/// that accepts a program can introduce children. Quoted data remains data.
pub(crate) enum ShellChildren<T = Expression> {
    Leaf,
    Test(Vec<crate::AgentShellStage>),
    Block(Box<T>),
    Branch {
        condition: Box<T>,
        yes: Option<Box<T>>,
        no: Option<Box<T>>,
    },
    Rows {
        operation: ShellRowOperation,
        program: Arc<ShellRowProgram>,
        read_only: bool,
        parallelism: Option<NonZeroUsize>,
        pipelines: Vec<Vec<ShellReviewStep>>,
    },
    Template {
        tokens: Vec<ShellToken>,
        pipelines: Vec<Vec<ShellReviewStep>>,
    },
}

impl<T> ShellChildren<T> {
    pub(crate) fn expressions(&self) -> impl Iterator<Item = &T> {
        let (first, yes, no) = match self {
            Self::Block(body) => (Some(body.as_ref()), None, None),
            Self::Branch { condition, yes, no } => {
                (Some(condition.as_ref()), yes.as_deref(), no.as_deref())
            }
            _ => (None, None, None),
        };
        first.into_iter().chain(yes).chain(no)
    }
    pub(crate) fn expressions_mut(&mut self) -> impl Iterator<Item = &mut T> {
        let (first, yes, no) = match self {
            Self::Block(body) => (Some(body.as_mut()), None, None),
            Self::Branch { condition, yes, no } => (
                Some(condition.as_mut()),
                yes.as_deref_mut(),
                no.as_deref_mut(),
            ),
            _ => (None, None, None),
        };
        first.into_iter().chain(yes).chain(no)
    }
}
impl ShellChildren {
    pub(crate) fn lower(command: &ShellCommand) -> Result<Self> {
        let (operation, program, parallelism) = match command {
            ShellCommand::RunAs(args) => {
                let body = args.body.trim();
                eyre::ensure!(
                    body.starts_with('{') && body.ends_with('}'),
                    "expected run-as agent {{ ... }}"
                );
                return Ok(Self::Block(Box::new(
                    crate::IfCommand::strip_braces(body).parse()?,
                )));
            }
            ShellCommand::If(args) => {
                let (condition, yes, no) = args.parse_branches()?;
                return Ok(Self::Branch {
                    condition: Box::new(condition),
                    yes: yes.map(Box::new),
                    no: no.map(Box::new),
                });
            }
            ShellCommand::ForEach(args) => {
                let tokens = args.template()?;
                let pipelines = tokens
                    .split(|t| matches!(t, ShellToken::Semicolon))
                    .filter(|s| !s.is_empty())
                    .map(|statement| {
                        statement
                            .split(|t| matches!(t, ShellToken::Pipe))
                            .map(ShellReviewStep::template)
                            .collect::<Result<Vec<_>>>()
                            .map(|steps| steps.into_iter().flatten().collect())
                    })
                    .collect::<Result<_>>()?;
                return Ok(Self::Template { tokens, pipelines });
            }
            ShellCommand::Map(args) => (
                args.row_operation()?,
                args.selection.row_program()?,
                args.selection.row_parallelism(),
            ),
            ShellCommand::Select(args) => (
                ShellRowOperation::Map,
                args.row_program()?,
                args.row_parallelism(),
            ),
            ShellCommand::Extend(args) => (ShellRowOperation::Extend, Some(args.program()?), None),
            ShellCommand::Where(args) if !args.expression.is_empty() => {
                (ShellRowOperation::Filter, Some(args.program()?), None)
            }
            ShellCommand::Hide(_)
            | ShellCommand::Echo(_)
            | ShellCommand::Variable(_)
            | ShellCommand::Snapshot(_)
            | ShellCommand::Cancel(_)
            | ShellCommand::Write(_)
            | ShellCommand::Read(_)
            | ShellCommand::Substring(_)
            | ShellCommand::New(_)
            | ShellCommand::Try(_)
            | ShellCommand::Limit(_)
            | ShellCommand::Where(_)
            | ShellCommand::WhereVariant(_)
            | ShellCommand::Find(_)
            | ShellCommand::Chars(_)
            | ShellCommand::Lines(_)
            | ShellCommand::Flatten(_)
            | ShellCommand::From(_)
            | ShellCommand::Unique(_)
            | ShellCommand::SetDiff(_)
            | ShellCommand::Count(_)
            | ShellCommand::Disclose(_)
            | ShellCommand::Shape(_)
            | ShellCommand::Job(_)
            | ShellCommand::Stream(_)
            | ShellCommand::Account(_)
            | ShellCommand::Agent(_)
            | ShellCommand::As(_)
            | ShellCommand::Safety(_)
            | ShellCommand::Background(_)
            | ShellCommand::Debug(_)
            | ShellCommand::Declassify(_)
            | ShellCommand::Deny(_)
            | ShellCommand::RequireReview(_)
            | ShellCommand::Error(_)
            | ShellCommand::Call(_)
            | ShellCommand::Field(_)
            | ShellCommand::Help(_)
            | ShellCommand::Info(_)
            | ShellCommand::Is(_)
            | ShellCommand::Assert(_)
            | ShellCommand::Last(_)
            | ShellCommand::Mod(_)
            | ShellCommand::Notebook(_)
            | ShellCommand::Files(_)
            | ShellCommand::Open(_)
            | ShellCommand::Path(_)
            | ShellCommand::Pause(_)
            | ShellCommand::Pick(_)
            | ShellCommand::Solicit(_)
            | ShellCommand::Permit(_)
            | ShellCommand::Repo(_)
            | ShellCommand::Request(_)
            | ShellCommand::Reverse(_)
            | ShellCommand::Review(_)
            | ShellCommand::Scope(_)
            | ShellCommand::Sort(_)
            | ShellCommand::Time(_)
            | ShellCommand::ToolResult(_)
            | ShellCommand::Trace(_)
            | ShellCommand::Tutor(_)
            | ShellCommand::Ui(_)
            | ShellCommand::Value(_)
            | ShellCommand::Warn(_) => return Ok(Self::Leaf),
        };
        let Some(program) = program else {
            return Ok(Self::Leaf);
        };
        operation.validate(&program)?;
        let pipelines = PlannedRows::unbound(&program)?;
        Ok(Self::Rows {
            operation,
            program: Arc::new(program),
            read_only: true,
            parallelism,
            pipelines,
        })
    }

    pub(crate) fn reads(&self, name: &str) -> bool {
        fn expression(program: &Expression, name: &str) -> bool {
            std::iter::once(program)
                .chain(&program.following_statements)
                .flat_map(|statement| &statement.commands)
                .any(|stage| stage.args().reads_workspace(name))
        }
        fn rows(steps: &[Vec<ShellReviewStep>], name: &str) -> bool {
            steps.iter().flatten().any(|step| match step {
                ShellReviewStep::Concrete(stage, _) => stage.args().reads_workspace(name),
                ShellReviewStep::Row(_, nested) => rows(nested, name),
                // A deferred row operand may supply the variable name at dispatch.
                ShellReviewStep::Deferred(_) => true,
                ShellReviewStep::Provider(_) => false,
            })
        }
        match self {
            Self::Block(body) => expression(body, name),
            Self::Branch { condition, yes, no } => std::iter::once(condition)
                .chain(yes)
                .chain(no)
                .any(|branch| expression(branch, name)),
            Self::Rows { pipelines, .. } | Self::Template { pipelines, .. } => {
                rows(pipelines, name)
            }
            Self::Leaf | Self::Test(_) => false,
        }
    }

    pub(crate) fn pipelines(&self) -> &[Vec<ShellReviewStep>] {
        match self {
            Self::Rows { pipelines, .. } | Self::Template { pipelines, .. } => pipelines,
            Self::Block(_) | Self::Test(_) | Self::Leaf | Self::Branch { .. } => &[],
        }
    }
}

use crate::CloudTerrastodonShellExpression as Expression;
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
pub(crate) enum ShellChildren {
    Leaf,
    Branch {
        condition: Box<Expression>,
        yes: Option<Box<Expression>>,
        no: Option<Box<Expression>>,
    },
    Rows {
        operation: ShellRowOperation,
        program: Arc<ShellRowProgram>,
        parallelism: Option<NonZeroUsize>,
        pipelines: Vec<Vec<ShellReviewStep>>,
    },
    Template {
        tokens: Vec<ShellToken>,
        pipelines: Vec<Vec<ShellReviewStep>>,
    },
}

impl ShellChildren {
    pub(crate) fn lower(command: &ShellCommand) -> Result<Self> {
        let (operation, program, parallelism) = match command {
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
            _ => return Ok(Self::Leaf),
        };
        let Some(program) = program else {
            return Ok(Self::Leaf);
        };
        operation.validate(&program)?;
        let pipelines = ShellReviewStep::rows(&program)?;
        Ok(Self::Rows {
            operation,
            program: Arc::new(program),
            parallelism,
            pipelines,
        })
    }

    pub(crate) fn reads(&self, name: &str) -> bool {
        fn expression(program: &Expression, name: &str) -> bool {
            std::iter::once(program)
                .chain(&program.following_statements)
                .flat_map(|statement| &statement.commands)
                .any(|stage| stage.args.reads_workspace(name))
        }
        fn rows(steps: &[Vec<ShellReviewStep>], name: &str) -> bool {
            steps.iter().flatten().any(|step| match step {
                ShellReviewStep::Concrete(stage) => stage.args.reads_workspace(name),
                ShellReviewStep::Row(_, nested) => rows(nested, name),
                // A deferred row operand may supply the variable name at dispatch.
                ShellReviewStep::Deferred(_) => true,
                ShellReviewStep::Switch(..) | ShellReviewStep::Provider(_) => false,
            })
        }
        match self {
            Self::Branch { condition, yes, no } => std::iter::once(condition)
                .chain(yes)
                .chain(no)
                .any(|branch| expression(branch, name)),
            Self::Rows { pipelines, .. } | Self::Template { pipelines, .. } => {
                rows(pipelines, name)
            }
            Self::Leaf => false,
        }
    }

    pub(crate) fn pipelines(&self) -> &[Vec<ShellReviewStep>] {
        match self {
            Self::Rows { pipelines, .. } | Self::Template { pipelines, .. } => pipelines,
            Self::Leaf | Self::Branch { .. } => &[],
        }
    }
}

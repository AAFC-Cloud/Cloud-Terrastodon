use crate::CloudTerrastodonShellExpression;
use crate::IfCommand;
use crate::MapCommand;
use crate::RunAsCommand;
use crate::SafetyArgs;
use crate::SafetyCommand;
use crate::SafetyPreflightArgs;
use crate::SelectCommand;
use crate::ShellCommand;
use crate::extend_command::ExtendCommand;
use crate::for_each_command::ForEachCommand;
use crate::shell_children::ShellChildren;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_stage_command::ShellStageCommand;
use crate::where_command::WhereCommand;
use eyre::Result;
use facet::Facet;

/// The strongest agent permission a cell can require on any executable path.
/// A preview inspects the selected profile but cannot run the quoted expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotebookAgentAccess {
    None,
    Preview,
    Run,
}

impl NotebookAgentAccess {
    pub(crate) fn expression(expression: &CloudTerrastodonShellExpression) -> Result<Self> {
        let mut access = Self::None;
        for stage in &expression.commands {
            access = access.max(Self::command(stage.args())?);
        }
        for next in &expression.following_statements {
            access = access.max(Self::expression(next)?);
        }
        Ok(access)
    }

    fn command(command: &ShellStageCommand) -> Result<Self> {
        match command.shell_command() {
            Some(ShellCommand::RunAs(_)) => return Ok(Self::Run),
            Some(ShellCommand::Safety(SafetyArgs {
                command: SafetyCommand::Preflight(_),
            })) => return Ok(Self::Preview),
            _ => {}
        }
        let children = command.children()?;
        if let ShellChildren::Branch { condition, yes, no } = children {
            let mut access = Self::expression(condition)?;
            for branch in yes.iter().chain(no) {
                access = access.max(Self::expression(branch)?);
            }
            return Ok(access);
        }
        Self::rows(children.pipelines())
    }

    fn rows(pipelines: &[Vec<ShellReviewStep>]) -> Result<Self> {
        let mut access = Self::None;
        for step in pipelines.iter().flatten() {
            access = access.max(match step {
                ShellReviewStep::Row(_, nested) => Self::rows(nested)?,
                ShellReviewStep::Concrete(stage, _) => Self::command(stage.args())?,
                ShellReviewStep::Deferred(command) => {
                    let shape = command.registration.shape;
                    if shape == SafetyPreflightArgs::SHAPE {
                        Self::Preview
                    } else if shape == RunAsCommand::SHAPE
                        || shape == IfCommand::SHAPE
                        || shape == ForEachCommand::SHAPE
                        || shape == MapCommand::SHAPE
                        || shape == SelectCommand::SHAPE
                        || shape == ExtendCommand::SHAPE
                        || shape == WhereCommand::SHAPE
                    {
                        Self::Run
                    } else {
                        Self::None
                    }
                }
                ShellReviewStep::Provider(_) => Self::None,
            });
        }
        Ok(access)
    }
}

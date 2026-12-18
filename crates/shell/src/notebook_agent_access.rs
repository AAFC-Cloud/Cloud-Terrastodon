use crate::CloudTerrastodonShellExpression;
use crate::ShellCommand;
use crate::shell_children::ShellChildren;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_stage_command::ShellStageCommand;
use eyre::Result;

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
            access = access.max(Self::command(&stage.args)?);
        }
        for next in &expression.following_statements {
            access = access.max(Self::expression(next)?);
        }
        Ok(access)
    }

    fn command(command: &ShellStageCommand) -> Result<Self> {
        match command.shell_command() {
            Some(ShellCommand::RunAs(_)) => return Ok(Self::Run),
            Some(ShellCommand::Auth(_)) => return Ok(Self::Preview),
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
                ShellReviewStep::Switch(..) => Self::Run,
                ShellReviewStep::Row(_, nested) => Self::rows(nested)?,
                ShellReviewStep::Concrete(stage) => Self::command(&stage.args)?,
                ShellReviewStep::Deferred(command) => match command.name.as_str() {
                    "auth preflight" => Self::Preview,
                    "run-as" | "if" | "for-each" | "map" | "select" | "extend" | "where" => {
                        Self::Run
                    }
                    _ => Self::None,
                },
                ShellReviewStep::Provider(_) => Self::None,
            });
        }
        Ok(access)
    }
}

use crate::CloudTerrastodonShellExpression;
use crate::PipelineInput;
use crate::ShellCommand;
use crate::ShellNotebookCell;
use crate::ShellPipelineShape;
use crate::ShellVariables;
use crate::variable_command::VariableSubcommand;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use std::cell::RefCell;
use std::collections::HashMap;

// Nested row pipelines re-enter the same synchronous planner. Scope these
// declarations to this check so runtime workspaces never contain dummy values.
tokio::task_local! {
    static BINDINGS: RefCell<HashMap<String, Option<ShellPipelineShape>>>;
}

pub(crate) fn active() -> bool {
    BINDINGS.try_with(|_| ()).is_ok()
}

pub(crate) fn lookup(name: &str) -> Result<Option<ShellPipelineShape>> {
    BINDINGS.with(|b| {
        b.borrow()
            .get(name)
            .cloned()
            .ok_or_else(|| eyre!("Variable {name:?} has not been declared yet"))
    })
}

/// Check notebook code in document order without invoking commands. Unknown
/// output shapes remain distinct from variables that have never been assigned.
pub fn preflight_notebook(cells: &[ShellNotebookCell]) -> Result<()> {
    BINDINGS.sync_scope(RefCell::default(), || {
        for (index, cell) in cells.iter().enumerate() {
            if let ShellNotebookCell::Code(source) = cell
                && !source.trim().is_empty()
            {
                check_cell(source).wrap_err_with(|| format!("Notebook cell {}", index + 1))?;
            }
        }
        Ok(())
    })
}

fn check_cell(source: &str) -> Result<()> {
    let expression: CloudTerrastodonShellExpression = source.parse()?;
    for statement in std::iter::once(&expression).chain(&expression.following_statements) {
        for stage in &statement.commands {
            for (_, name) in stage.args().variable_reads() {
                lookup(name)?;
            }
        }
        CloudTerrastodonShellExpression::plan_stages(
            &statement.commands,
            PipelineInput::Absent,
            None,
            None,
        )?;
        if let Some((last, prefix)) = statement.commands.split_last()
            && let Some(ShellCommand::Variable(args)) = last.args().shell_command()
        {
            match &args.command {
                VariableSubcommand::Set(set) => {
                    ShellVariables::validate_name(&set.name)?;
                    let shape = CloudTerrastodonShellExpression::plan_stages(
                        prefix,
                        PipelineInput::Absent,
                        None,
                        None,
                    )?
                    .output_shape;
                    BINDINGS.with(|b| b.borrow_mut().insert(set.name.clone(), shape));
                }
                VariableSubcommand::Unset(unset) => {
                    BINDINGS.with(|b| b.borrow_mut().remove(&unset.name));
                }
                _ => {}
            }
        }
    }
    expression.review_notebook()?;
    Ok(())
}

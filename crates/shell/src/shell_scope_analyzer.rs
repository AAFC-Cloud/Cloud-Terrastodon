use crate::CloudTerrastodonPreparedShellExpression;
use crate::CloudTerrastodonShellExpression;
use crate::ShellCommand;
use crate::ShellVariables;
use crate::scope_command::ScopeSubcommand;
use crate::shell_children::ShellChildren;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_stage_command::ShellStageCommand;
use crate::variable_command::VariableSubcommand;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeSet;

/// Preparation can precede a workspace snapshot. When the snapshot is
/// available, every definite read must be satisfied before starting work.
#[derive(Clone)]
pub(crate) struct ShellScopeAnalyzer {
    frames: Vec<BTreeSet<String>>,
    absent: Vec<BTreeSet<String>>,
    known: bool,
}
impl ShellScopeAnalyzer {
    pub fn new(vars: Option<&ShellVariables>) -> Self {
        Self {
            frames: vec![
                vars.into_iter()
                    .flat_map(|v| v.iter().map(|(n, _)| n.to_owned()))
                    .collect(),
            ],
            absent: vec![BTreeSet::new()],
            known: vars.is_some(),
        }
    }

    pub fn analyze(&mut self, expression: &CloudTerrastodonShellExpression) -> Result<()> {
        let base = self.frames.len();
        for statement in std::iter::once(expression).chain(&expression.following_statements) {
            for stage in &statement.commands {
                self.command(stage.args(), base)?;
            }
        }
        ensure!(base == self.frames.len(), "unclosed scope push");
        Ok(())
    }

    pub fn check_prepared(&mut self, plan: &CloudTerrastodonPreparedShellExpression) -> Result<()> {
        self.known = true;
        self.analyze_prepared(plan)
    }
    pub fn analyze_prepared(
        &mut self,
        plan: &CloudTerrastodonPreparedShellExpression,
    ) -> Result<()> {
        self.statement(plan)?;
        ensure!(self.frames.len() == 1, "unclosed scope push");
        Ok(())
    }

    fn statement(&mut self, plan: &CloudTerrastodonPreparedShellExpression) -> Result<()> {
        if let ShellExecutionPlan::Pipeline {
            commands,
            following,
            ..
        } = &plan.execution
        {
            for call in commands {
                self.command(call.command(), 1)?;
            }
            for next in following {
                self.statement(next)?;
            }
        }
        Ok(())
    }

    fn rows(&self, pipelines: &[Vec<ShellReviewStep>]) -> Result<()> {
        for steps in pipelines {
            let mut row = self.clone();
            let base = row.frames.len();
            for step in steps {
                match step {
                    ShellReviewStep::Concrete(command, _) => row.command(command.args(), base)?,
                    ShellReviewStep::Row(_, nested) => row.rows(nested)?,
                    ShellReviewStep::Deferred(_) | ShellReviewStep::Provider(_) => {}
                }
            }
            ensure!(base == row.frames.len(), "unclosed row scope");
        }
        Ok(())
    }

    fn command(&mut self, command: &ShellStageCommand, base: usize) -> Result<()> {
        let top = self.frames.len() - 1;
        for (_, name) in command.variable_reads() {
            let name = name.trim();
            ensure!(
                self.frames.iter().any(|frame| frame.contains(name))
                    || (!self.known && !self.absent.iter().any(|f| f.contains(name))),
                "Variable {name:?} does not exist in this scope"
            );
        }
        match command.shell_command() {
            Some(ShellCommand::Scope(scope)) => match scope.command {
                ScopeSubcommand::Push(_) => {
                    self.frames.push(BTreeSet::new());
                    self.absent.push(BTreeSet::new());
                }
                ScopeSubcommand::Pop(_) => {
                    ensure!(self.frames.len() > base, "cannot pop root variable scope");
                    let popped = self.frames.pop().unwrap_or_default();
                    self.absent.pop();
                    let parent = self.frames.len() - 1;
                    for name in popped {
                        if !self.frames.iter().any(|frame| frame.contains(&name)) {
                            self.absent[parent].insert(name);
                        }
                    }
                }
            },
            Some(ShellCommand::Variable(var)) => match &var.command {
                VariableSubcommand::Set(a) => {
                    self.absent[top].remove(a.name.trim());
                    self.frames[top].insert(a.name.trim().to_owned());
                }
                VariableSubcommand::Unset(a) => {
                    self.frames[top].remove(a.name.trim());
                    self.absent[top].insert(a.name.trim().to_owned());
                }
                VariableSubcommand::Show(_) => {}
            },
            _ => {}
        }
        let children = command.children()?;
        if let ShellChildren::Block(body) = children {
            self.analyze(body)?;
        }
        if let ShellChildren::Branch { condition, yes, no } = children {
            self.analyze(condition)?;
            let mut other = self.clone();
            if let Some(branch) = yes {
                self.analyze(branch)?;
            }
            if let Some(branch) = no {
                other.analyze(branch)?;
            }
            // A possible definition is rechecked in the selected branch.
            self.frames[top].extend(other.frames.remove(top));
            self.absent[top].retain(|n| other.absent[top].contains(n));
        }
        self.rows(children.pipelines())
    }
}

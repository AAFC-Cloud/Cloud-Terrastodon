use crate::{
    CloudTerrastodonShellExpression, ShellCommand, ShellVariables, scope_command::ScopeSubcommand,
    variable_command::VariableSubcommand,
};
use eyre::{Result, ensure};
use std::collections::BTreeSet;

/// Unknown workspace names are resolved at invocation. Reject only known losses.
#[derive(Clone)]
pub(crate) struct ShellScopeAnalyzer {
    frames: Vec<BTreeSet<String>>,
    absent: BTreeSet<String>,
}
impl ShellScopeAnalyzer {
    pub fn new(vars: Option<&ShellVariables>) -> Self {
        Self {
            frames: vec![
                vars.into_iter()
                    .flat_map(|v| v.iter().map(|(n, _)| n.to_owned()))
                    .collect(),
            ],
            absent: BTreeSet::new(),
        }
    }
    fn visible(&self, name: &str) -> bool {
        self.frames.iter().any(|frame| frame.contains(name))
    }
    pub fn analyze(&mut self, expression: &CloudTerrastodonShellExpression) -> Result<()> {
        let base = self.frames.len();
        for statement in std::iter::once(expression).chain(&expression.following_statements) {
            for stage in &statement.commands {
                let top = self.frames.len() - 1;
                match stage.args.shell_command() {
                    Some(ShellCommand::Scope(scope)) => match scope.command {
                        ScopeSubcommand::Push(_) => self.frames.push(BTreeSet::new()),
                        ScopeSubcommand::Pop(_) => {
                            ensure!(self.frames.len() > base, "cannot pop root variable scope");
                            self.absent.extend(self.frames.remove(top));
                        }
                    },
                    Some(ShellCommand::Variable(var)) => match &var.command {
                        VariableSubcommand::Set(a) => {
                            self.frames[top].insert(a.name.trim().to_owned());
                        }
                        VariableSubcommand::Unset(a) => {
                            self.frames[top].remove(a.name.trim());
                            self.absent.insert(a.name.trim().to_owned());
                        }
                        VariableSubcommand::Show(a) => {
                            let name = a.name.trim();
                            ensure!(
                                self.visible(name) || !self.absent.contains(name),
                                "Variable {name:?} does not exist in this scope"
                            );
                        }
                    },
                    Some(ShellCommand::If(args)) => {
                        let (condition, yes, no) = args.parse_branches()?;
                        self.analyze(&condition)?;
                        let mut other = self.clone();
                        if let Some(branch) = yes {
                            self.analyze(&branch)?;
                        }
                        if let Some(branch) = no {
                            other.analyze(&branch)?;
                        }
                        // A name may remain visible on either path.
                        self.frames[top].extend(other.frames.remove(top));
                        self.absent.retain(|n| other.absent.contains(n));
                    }
                    _ => {}
                }
            }
        }
        ensure!(base == self.frames.len(), "unclosed scope push");
        Ok(())
    }
}

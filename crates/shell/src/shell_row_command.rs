use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::shell_row_reference::ShellRowReference;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_splat::ShellSplat;
use crate::shell_token::ShellToken;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeSet;

/// A fixed command path with named flags and optional row-bound arguments.
pub(crate) struct ShellRowCommand {
    pub arguments: Vec<String>,
    pub splats: Vec<ShellRowReference>,
    pub explicit_flags: BTreeSet<String>,
    pub command: Option<&'static AgentShellCommand>,
    /// Includes the provider build key. Recheck it after binding every row.
    pub provider: Option<Box<AgentShellStage>>,
    pub needs_text: bool,
}

impl ShellRowCommand {
    pub(crate) fn bind(
        &self,
        scope: ShellRowScope<'_>,
        tokens: &mut Vec<ShellToken>,
    ) -> Result<()> {
        let mut splatted = Vec::new();
        let mut used = BTreeSet::new();
        for reference in &self.splats {
            let command = self
                .command
                .ok_or_else(|| eyre!("splat needs a fixed shell command"))?;
            for argument in ShellSplat::bind(reference.resolve_reflected(scope)?, command)
                .wrap_err_with(|| format!("binding splat @{}", reference.description()))?
            {
                let (flag, _) = argument
                    .split_once('=')
                    .ok_or_else(|| eyre!("splat produced an invalid named argument"))?;
                let name = flag.trim_start_matches('-');
                ensure!(
                    !self.explicit_flags.contains(name) && used.insert(name.to_owned()),
                    "splat supplies {flag} more than once in {}",
                    command.name,
                );
                splatted.push(ShellToken::Literal(argument));
            }
        }

        let mut flags = true;
        for argument in &self.arguments {
            let bound = if flags
                && let Some((flag, value)) = argument.split_once('=')
                && let Some(reference) = ShellRowReference::parse(value)?
            {
                let value = ShellRowValueExpression::scalar_argument(reference.resolve(scope)?)?;
                format!("{flag}={value}")
            } else if let Some(reference) = ShellRowReference::parse(argument)? {
                let value = ShellRowValueExpression::scalar_argument(reference.resolve(scope)?)?;
                ensure!(
                    !flags || !value.starts_with('-'),
                    "place -- before a positional row binding whose value begins with '-'"
                );
                value
            } else {
                if argument == "--" && flags {
                    tokens.append(&mut splatted);
                    flags = false;
                }
                argument.clone()
            };
            tokens.push(ShellToken::Literal(bound));
        }
        tokens.append(&mut splatted);
        Ok(())
    }
}

use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::ShellCommandContextRequirement;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use facet_value::Destructured;
use facet_value::peek_to_value;
use std::sync::Arc;

/// Evaluate `if { condition } { then } else { otherwise }`. The else clause is optional.
#[derive(Debug, Clone, Facet)]
pub struct IfCommand {
    /// Braced condition expression whose output truthiness chooses the branch.
    #[facet(figue::positional)]
    pub condition: String,
    /// Braced expression executed when the condition evaluates to a truthy value.
    #[facet(figue::positional)]
    pub then_branch: String,
    /// Optional `else { ... }` branch, executed when the condition is false.
    #[facet(figue::positional)]
    pub else_branch: Option<String>,
}

impl IfCommand {
    /// Keep the saved three-block form readable. Only recognize the keyword
    /// at the branch boundary, never inside one of the nested expressions.
    pub(crate) fn normalize_else(args: &mut Vec<String>) -> Result<()> {
        if args.get(3).is_some_and(|arg| arg == "else") {
            ensure!(
                args.len() == 5 && args[4].starts_with('{') && args[4].ends_with('}'),
                "expected a single braced block after `else` in `if {{ condition }} {{ then }} else {{ otherwise }}`"
            );
            args.remove(3);
        }
        Ok(())
    }

    /// Strip one outer `{ ... }` block wrapper if present and trim surrounding whitespace.
    pub(crate) fn strip_braces(block: &str) -> &str {
        let trimmed = block.trim();
        trimmed
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
            .map_or(trimmed, str::trim)
    }

    /// Parse only the condition expression from the cached rule-expression AST store.
    pub(crate) fn parse_cached_condition(&self) -> Result<Arc<CloudTerrastodonShellExpression>> {
        let condition_source = Self::strip_braces(&self.condition);
        ensure!(!condition_source.is_empty(), "if condition cannot be empty");
        CloudTerrastodonShellExpression::parse_cached_rule_expression(condition_source)
            .wrap_err("parsing if condition expression")
    }

    /// Parse only the `then` branch expression from the cached rule-expression AST store.
    pub(crate) fn parse_cached_then_branch(
        &self,
    ) -> Result<Option<Arc<CloudTerrastodonShellExpression>>> {
        let then_source = Self::strip_braces(&self.then_branch);
        if then_source.is_empty() {
            return Ok(None);
        }
        CloudTerrastodonShellExpression::parse_cached_rule_expression(then_source)
            .wrap_err("parsing if then-branch expression")
            .map(Some)
    }

    /// Parse only the `else` branch expression from the cached rule-expression AST store.
    pub(crate) fn parse_cached_else_branch(
        &self,
    ) -> Result<Option<Arc<CloudTerrastodonShellExpression>>> {
        match &self.else_branch {
            Some(raw) => {
                let else_source = Self::strip_braces(raw);
                if else_source.is_empty() {
                    Ok(None)
                } else {
                    CloudTerrastodonShellExpression::parse_cached_rule_expression(else_source)
                        .wrap_err("parsing if else-branch expression")
                        .map(Some)
                }
            }
            None => Ok(None),
        }
    }

    /// Parse the condition expression and optional `then` and `else` branch expressions.
    ///
    /// An empty `{}` `then` or `else` branch is represented as `None` (no-op).
    pub(crate) fn parse_branches(
        &self,
    ) -> Result<(
        CloudTerrastodonShellExpression,
        Option<CloudTerrastodonShellExpression>,
        Option<CloudTerrastodonShellExpression>,
    )> {
        let condition_source = Self::strip_braces(&self.condition);
        ensure!(!condition_source.is_empty(), "if condition cannot be empty");
        let condition = condition_source
            .parse::<CloudTerrastodonShellExpression>()
            .wrap_err("parsing if condition expression")?;

        let then_source = Self::strip_braces(&self.then_branch);
        let then_branch = if then_source.is_empty() {
            None
        } else {
            Some(
                then_source
                    .parse::<CloudTerrastodonShellExpression>()
                    .wrap_err("parsing if then-branch expression")?,
            )
        };

        let else_branch = match &self.else_branch {
            Some(raw) => {
                let else_source = Self::strip_braces(raw);
                if else_source.is_empty() {
                    None
                } else {
                    Some(
                        else_source
                            .parse::<CloudTerrastodonShellExpression>()
                            .wrap_err("parsing if else-branch expression")?,
                    )
                }
            }
            None => None,
        };

        Ok((condition, then_branch, else_branch))
    }

    /// Determine whether a condition's [`CliOutput`] evaluates to truthy.
    pub(crate) fn is_truthy(output: &CliOutput) -> Result<bool> {
        let Some(peek) = output.peek_facet() else {
            return Ok(false);
        };
        let value = peek_to_value(peek).wrap_err("reading condition value for if")?;
        Ok(match value.destructure() {
            Destructured::Null => false,
            Destructured::Bool(boolean) => boolean,
            Destructured::Number(number) => number.to_f64_lossy() != 0.0,
            Destructured::String(text) => !text.as_str().is_empty(),
            Destructured::Bytes(bytes) => !bytes.is_empty(),
            Destructured::Array(array) => !array.is_empty(),
            Destructured::Object(object) => !object.is_empty(),
            _ => true,
        })
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }
}

cloud_terrastodon_registry::register_thing!(IfCommand);
cloud_terrastodon_registry::register_agent_command!(IfCommand, effects = []);
crate::register_shell_command_context!(
    IfCommand,
    ShellCommandContextRequirement::new::<IfCommand>().with_local_rule_evaluation(true),
);

#[cfg(test)]
mod tests {
    use super::IfCommand;
    use cloud_terrastodon_app::CliOutput;
    use eyre::Result;
    use facet_value::Value;

    #[test]
    fn strips_single_outer_brace_pair_and_trims() {
        assert_eq!(IfCommand::strip_braces("{ value true }"), "value true");
        assert_eq!(IfCommand::strip_braces("{}"), "");
        assert_eq!(IfCommand::strip_braces("  {   }  "), "");
        assert_eq!(
            IfCommand::strip_braces("{ if { value true } { echo ok } }"),
            "if { value true } { echo ok }"
        );
        assert_eq!(IfCommand::strip_braces("echo ok"), "echo ok");
    }

    #[test]
    fn evaluates_truthiness_across_facet_value_kinds() -> Result<()> {
        assert!(!IfCommand::is_truthy(&CliOutput::none())?);

        for (json, expected) in [
            ("true", true),
            ("false", false),
            ("null", false),
            ("0", false),
            ("0.0", false),
            ("1", true),
            ("-3.5", true),
            ("\"\"", false),
            ("\"ok\"", true),
            ("[]", false),
            ("[1]", true),
            ("{}", false),
            ("{\"k\":1}", true),
        ] {
            let value: Value = facet_json::from_str(json)?;
            assert_eq!(
                IfCommand::is_truthy(&CliOutput::facet(value))?,
                expected,
                "unexpected truthiness for {json}"
            );
        }
        Ok(())
    }
}

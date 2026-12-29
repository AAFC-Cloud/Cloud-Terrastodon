use crate::AgentShellCommand;
use crate::RuleEvaluationContext;
use crate::ShellComparison;
use crate::qualified_enum_variant::QualifiedEnumVariant;
use crate::rule_operand::RuleOperand;
use crate::rule_request_path::RuleRequestPath;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

#[derive(Clone, Facet)]
pub struct IsCommand {
    /// Compare a JSON value or a qualified registered enum variant such as
    /// ResultDisclosureOutcomeKind::PrepareError. Rules also accept request
    /// references, `unset` (missing or null), and context-dependent aliases.
    /// On $request.operation, use a full path such as cloud_terrastodon_shell::help_command::HelpCommand.
    #[facet(figue::positional)]
    pub expected: Option<String>,
    /// Compare with ==, !=, <, <=, >, >= or not. Equality is the default.
    #[facet(figue::named, default, skip_serializing_if = Option::is_none)]
    pub comparison: Option<ShellComparison>,
    #[facet(figue::named, default)]
    pub present: bool,
    #[facet(figue::named, default)]
    pub missing: bool,
    #[facet(figue::named, default)]
    pub one_of: bool,
    /// JSON array of canonical argument names allowed to vary in an authorization comparison.
    #[facet(figue::named, default)]
    pub except_arguments: Option<String>,
    /// Match when the input string starts with this prefix.
    #[facet(figue::named, default)]
    pub starts_with: Option<String>,
    /// Match when the input string ends with this suffix.
    #[facet(figue::named, default)]
    pub ends_with: Option<String>,
}

impl IsCommand {
    /// Keep the original spelling for review while giving Figue a typed operator.
    pub(crate) fn normalize_comparison(args: &mut Vec<String>) {
        let Some(operator) = args.get(1) else { return };
        let name = match operator.as_str() {
            "==" | "eq" | "-eq" => "eq",
            "!=" | "not" | "ne" | "-ne" => "ne",
            "<" | "lt" | "-lt" => "lt",
            "<=" | "le" | "-le" => "le",
            ">" | "gt" | "-gt" => "gt",
            ">=" | "ge" | "-ge" => "ge",
            _ => return,
        };
        args[1] = format!("--comparison={name}");
        if args
            .get(2)
            .is_some_and(|s| s.starts_with('-') && !s.starts_with("--"))
        {
            args.insert(2, "--".to_owned());
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            !self.present
                && !self.missing
                && !self.expected.as_deref().is_some_and(|s| s.starts_with('$')),
            "Presence checks and request references require rule evaluation"
        );
        self.prepare_in_rule(None)?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn prepare_in_rule(&self, request_path: Option<&RuleRequestPath<'_>>) -> Result<()> {
        let string_predicate = self.starts_with.is_some() || self.ends_with.is_some();
        ensure!(
            usize::from(self.present)
                + usize::from(self.missing)
                + usize::from(self.expected.is_some())
                + usize::from(self.starts_with.is_some())
                + usize::from(self.ends_with.is_some())
                == 1,
            "Choose one comparison or presence check"
        );
        if string_predicate {
            ensure!(
                !self.one_of && self.except_arguments.is_none(),
                "Incompatible string predicate options"
            );
            ensure!(
                matches!(
                    self.comparison,
                    None | Some(ShellComparison::Eq | ShellComparison::Ne)
                ),
                "--starts-with and --ends-with only support equality or `is not`"
            );
            return Ok(());
        }
        ensure!(
            self.comparison.is_none()
                || (self.expected.is_some() && !self.one_of && self.except_arguments.is_none()),
            "A comparison requires a single value and cannot be combined with a presence, set or argument check"
        );
        if let Some(path) = self.expected.as_deref().filter(|s| s.starts_with('$')) {
            RuleRequestPath::parse(path)?.shape()?;
        } else if let Some(path) = request_path
            && self.rule_operand(path)?.is_some()
        {
            ensure!(
                !self.one_of
                    && self.except_arguments.is_none()
                    && matches!(
                        self.comparison,
                        None | Some(ShellComparison::Eq | ShellComparison::Ne)
                    ),
                "Request predicates and enum variants only support equality or `is not`"
            );
        } else if request_path.is_none() && self.qualified_enum_variant()?.is_some() {
            ensure!(
                !self.one_of
                    && self.except_arguments.is_none()
                    && matches!(
                        self.comparison,
                        None | Some(ShellComparison::Eq | ShellComparison::Ne)
                    ),
                "Enum variants only support equality or `is not`"
            );
        } else if self.expected.is_some() {
            let expected = self.expected_value()?;
            ensure!(
                !self.one_of || expected.as_array().is_some(),
                "Expected a JSON array"
            );
            self.constraint(&expected)?;
        }
        eyre::ensure!(
            self.expected.is_some() || (!self.one_of && self.except_arguments.is_none()),
            "Incompatible presence options"
        );
        ensure!(
            !self.one_of || self.except_arguments.is_none(),
            "Choose either --one-of or --except-arguments"
        );
        Ok(())
    }

    fn qualified_enum_variant(&self) -> Result<Option<QualifiedEnumVariant>> {
        match self.expected.as_deref() {
            Some(source) => QualifiedEnumVariant::parse(source),
            None => Ok(None),
        }
    }

    fn expected_value(&self) -> Result<Value> {
        let value = self
            .expected
            .as_deref()
            .ok_or_else(|| eyre!("Presence checks require a request path"))?;
        if matches!(value, "permit" | "deny" | "ask" | "abstain") {
            return Ok(Value::from(value));
        }
        facet_json::from_str(value).wrap_err("reading the expected JSON value for is")
    }

    fn rule_operand(&self, path: &RuleRequestPath<'_>) -> Result<Option<RuleOperand>> {
        match self.expected.as_deref() {
            Some(source) => RuleOperand::parse(path, source),
            None => Ok(None),
        }
    }

    fn matches_string_predicate(&self, actual: &Value) -> Option<bool> {
        let negate = self.comparison == Some(ShellComparison::Ne);
        if let Some(prefix) = &self.starts_with {
            let matched = actual
                .as_string()
                .is_some_and(|text| text.as_str().starts_with(prefix.as_str()));
            return Some(matched != negate);
        }
        if let Some(suffix) = &self.ends_with {
            let matched = actual
                .as_string()
                .is_some_and(|text| text.as_str().ends_with(suffix.as_str()));
            return Some(matched != negate);
        }
        None
    }

    pub(crate) fn compare(
        &self,
        path: &RuleRequestPath<'_>,
        context: &RuleEvaluationContext,
    ) -> Result<bool> {
        if let Some(operand) = self.rule_operand(path)? {
            let matches = operand.matches(context, path)?;
            return Ok(matches != (self.comparison == Some(ShellComparison::Ne)));
        }
        let actual = path.resolve(context)?;
        if self.present || self.missing {
            return Ok(actual.is_some() == self.present);
        }
        let Some(actual) = actual else {
            return Ok(false);
        };
        if let Some(matched) = self.matches_string_predicate(&actual) {
            return Ok(matched);
        }
        let expected = if let Some(path) = self.expected.as_deref().filter(|s| s.starts_with('$')) {
            let Some(value) = RuleRequestPath::parse(path)?.resolve(context)? else {
                return Ok(false);
            };
            value
        } else {
            self.expected_value()?
        };
        self.matches(&actual, &expected)
    }

    fn matches(&self, actual: &Value, expected: &Value) -> Result<bool> {
        if self.one_of {
            return Ok(expected
                .as_array()
                .ok_or_else(|| eyre!("Expected a JSON array"))?
                .iter()
                .any(|item| item == actual));
        }
        match self.constraint(expected)? {
            Some(rule) => Ok(rule.matches_arguments(canonical(actual).as_ref())),
            None => self
                .comparison
                .unwrap_or(ShellComparison::Eq)
                .matches(actual, expected),
        }
    }
    fn constraint(&self, expected: &Value) -> Result<Option<OperationAuthorizationArgumentMatch>> {
        let Some(fields) = &self.except_arguments else {
            return Ok(None);
        };
        let reviewed = canonical(expected).ok_or_else(|| eyre!("expected canonical arguments"))?;
        let constraint = OperationAuthorizationArgumentMatch::ExceptFields {
            reviewed: reviewed.clone(),
            fields: facet_json::from_str(fields)?,
        };
        eyre::ensure!(
            constraint.matches_arguments(Some(&reviewed)),
            "Choose one or more existing arguments to vary"
        );
        Ok(Some(constraint))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("is requires output from a previous command"))?;
        if self.starts_with.is_some() || self.ends_with.is_some() {
            return input.project_facet(|actual| {
                scope.bail_if_cancelled()?;
                Ok(self
                    .matches_string_predicate(&peek_to_value(actual)?)
                    .unwrap_or(false))
            });
        }
        if let Some(variant) = self.qualified_enum_variant()? {
            let negate = self.comparison == Some(ShellComparison::Ne);
            return input.project_facet(|actual| {
                scope.bail_if_cancelled()?;
                Ok(variant.matches(actual)? != negate)
            });
        }
        let expected = self.expected_value()?;
        input.project_facet(|actual| {
            scope.bail_if_cancelled()?;
            self.matches(&peek_to_value(actual)?, &expected)
        })
    }
}

fn canonical(wrapper: &Value) -> Option<CanonicalOperationArguments> {
    Some(CanonicalOperationArguments::new(
        wrapper.as_object()?.get("value")?.clone(),
    ))
}

cloud_terrastodon_registry::register_agent_command!(IsCommand, effects = []);

#[cfg(test)]
mod tests {
    use crate::CloudTerrastodonShellExpression;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use eyre::Result;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn qualified_enum_literal_requires_registered_type_and_real_enum_value() -> Result<()> {
        use super::IsCommand;
        use super::QualifiedEnumVariant;
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_execution::ExecutionOrigin;
        use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
        use facet_reflect::Peek;
        let source = "ResultDisclosureOutcomeKind::PrepareError";
        let operand = QualifiedEnumVariant::parse(source)?.expect("qualified enum");
        assert!(operand.matches(Peek::new(&ResultDisclosureOutcomeKind::PrepareError))?);
        assert!(!operand.matches(Peek::new(&ResultDisclosureOutcomeKind::ExecutionError))?);
        assert!(!operand.matches(Peek::new(&ResultDisclosureOutcomeKind::Output))?);
        assert!(operand.matches(Peek::new(&ExecutionOrigin::Agent)).is_err());
        assert!(
            operand
                .matches(Peek::new(&"prepare-error".to_owned()))
                .is_err()
        );
        assert!(QualifiedEnumVariant::parse("ResultDisclosureOutcomeKind::Missing").is_err());
        assert!(
            QualifiedEnumVariant::parse(r#""ResultDisclosureOutcomeKind::PrepareError""#)?
                .is_none()
        );
        CancellationToken::new().with_scope(|scope| {
            let negated = IsCommand {
                expected: Some(source.to_owned()),
                comparison: Some(crate::ShellComparison::Ne),
                present: false,
                missing: false,
                one_of: false,
                except_arguments: None,
                starts_with: None,
                ends_with: None,
            };
            negated.prepare_in_rule(None)?;
            assert!(
                negated
                    .clone()
                    .invoke(Some(CliOutput::facet("prepare-error".to_owned())), &scope)
                    .is_err()
            );
            let actual = negated.invoke(
                Some(CliOutput::facet(ResultDisclosureOutcomeKind::Output)),
                &scope,
            )?;
            assert!(*actual.peek_facet().unwrap().get::<bool>()?);
            Ok(())
        })
    }

    #[tokio::test]
    async fn is_compares_values_and_preserves_null_and_equality() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for (source, expected) in [
                    ("1 | is 1", true),
                    ("1 | is == 1", true),
                    ("1 | is != 1", false),
                    ("1 | is < 2", true),
                    ("1 | is <= 1", true),
                    ("1 | is > 1", false),
                    ("1 | is >= 1", true),
                    ("[1,2] | count | is >= 1", true),
                    ("[] | count | is >= 1", false),
                    ("value null | is not null", false),
                    ("echo hi | is not null", true),
                    ("1 | is -ge -2", true),
                    ("1 | is lt 1", false),
                    ("1 | is --one-of [1,2]", true),
                    (
                        r#"echo "cttranscript-session.txt" | is --starts-with "cttranscript""#,
                        true,
                    ),
                    (
                        r#"echo "other.txt" | is --starts-with "cttranscript""#,
                        false,
                    ),
                    (
                        r#"echo "other.txt" | is not --starts-with "cttranscript""#,
                        true,
                    ),
                    (
                        r#"echo "cttranscript-session.txt" | is --ends-with ".txt""#,
                        true,
                    ),
                    (
                        r#"echo "cttranscript-session.mp4" | is --ends-with ".txt""#,
                        false,
                    ),
                    (
                        r#"echo "cttranscript-session.mp4" | is not --ends-with ".txt""#,
                        true,
                    ),
                    (r#"1 | is --starts-with "1""#, false),
                ] {
                    let output = source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare(&executor)
                        .await?
                        .invoke(&executor)
                        .await?;
                    assert_eq!(
                        *output.peek_facet().unwrap().get::<bool>()?,
                        expected,
                        "{source}"
                    );
                }
                for source in [
                    "1 | is >=",
                    "1 | is not",
                    "1 | is < --one-of [1,2]",
                    "echo hi | is >= 1",
                    r#"echo hi | is --starts-with "h" --ends-with "i""#,
                    r#"echo hi | is < --starts-with "h""#,
                    r#"echo hi | is --starts-with "h" "hi""#,
                ] {
                    let result = async {
                        source
                            .parse::<CloudTerrastodonShellExpression>()?
                            .prepare(&executor)
                            .await?
                            .invoke(&executor)
                            .await
                    }
                    .await;
                    assert!(result.is_err(), "{source}");
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn rejects_rule_only_tests_and_invalid_sets_before_execution() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for test in ["--missing", "--present", "$request.origin", "--one-of 1"] {
                    let expression = format!("value 1 | is {test}")
                        .parse::<CloudTerrastodonShellExpression>()?;
                    let Err(error) = expression.prepare(&executor).await else {
                        panic!("prepared {test}");
                    };
                    let diagnostic = format!("{error:#}");
                    assert!(
                        diagnostic.contains("rule evaluation") || diagnostic.contains("JSON array"),
                        "{diagnostic}"
                    );
                }
                eyre::Ok(())
            })
            .await
    }
}

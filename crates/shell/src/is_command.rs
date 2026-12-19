use crate::AgentShellCommand;
use crate::RuleEvaluationContext;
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
    /// The JSON value to compare with the previous result.
    #[facet(figue::positional)]
    pub expected: Option<String>,
    #[facet(figue::named, default)]
    pub present: bool,
    #[facet(figue::named, default)]
    pub missing: bool,
    #[facet(figue::named, default)]
    pub one_of: bool,
    /// JSON array of canonical argument names allowed to vary in an authorization comparison.
    #[facet(figue::named, default)]
    pub except_arguments: Option<String>,
}

impl IsCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            !self.present
                && !self.missing
                && !self.expected.as_deref().is_some_and(|s| s.starts_with('$')),
            "Presence checks and request references require rule evaluation"
        );
        self.prepare_in_rule()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn prepare_in_rule(&self) -> Result<()> {
        ensure!(
            usize::from(self.present)
                + usize::from(self.missing)
                + usize::from(self.expected.is_some())
                == 1,
            "Choose one comparison or presence check"
        );
        if let Some(path) = self.expected.as_deref().filter(|s| s.starts_with('$')) {
            RuleEvaluationContext::selectors(path)?;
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

    fn expected_value(&self) -> Result<Value> {
        facet_json::from_str(
            self.expected
                .as_deref()
                .ok_or_else(|| eyre!("Presence checks require a request path"))?,
        )
        .wrap_err("reading the expected JSON value for is")
    }

    pub(crate) fn compare(
        &self,
        actual: Option<Value>,
        context: &RuleEvaluationContext,
    ) -> Result<bool> {
        if self.present || self.missing {
            return Ok(actual.is_some() == self.present);
        }
        let Some(actual) = actual else {
            return Ok(false);
        };
        let expected = if let Some(path) = self.expected.as_deref().filter(|s| s.starts_with('$')) {
            let Some(value) = context.resolve(&RuleEvaluationContext::selectors(path)?)? else {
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
        Ok(match self.constraint(expected)? {
            Some(rule) => rule.matches_arguments(canonical(actual).as_ref()),
            None => actual == expected,
        })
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

cloud_terrastodon_registry::register_agent_command!(IsCommand, ask_by_default: false, effects = []);

#[cfg(test)]
mod tests {
    use crate::CloudTerrastodonShellExpression;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use eyre::Result;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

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

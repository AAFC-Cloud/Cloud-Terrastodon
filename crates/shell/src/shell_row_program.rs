use crate::AgentApprovalStore;
use crate::ShellPipelineShape;
use crate::ShellVariables;
use crate::shell_row_expression::ShellRowExpression;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet_value::VObject;
use facet_value::Value;
use std::collections::HashSet;
use std::str::FromStr;

/// A row expression or an explicit record built from named row expressions.
pub(crate) enum ShellRowProgram {
    Expression(ShellRowExpression),
    Record(Vec<(String, ShellRowExpression)>),
}

impl FromStr for ShellRowProgram {
    type Err = eyre::Report;

    fn from_str(source: &str) -> Result<Self> {
        let entries = ShellTokenStream::split_top_level(source, &[','])?;
        if let Some(first) = entries.first()
            && Self::assignment(first).is_some()
        {
            let mut seen = HashSet::new();
            let fields = entries
                .iter()
                .map(|entry| {
                    let (name, expression) = Self::assignment(entry).ok_or_else(|| {
                        eyre::eyre!("expected name = expression or name: expression in {entry:?}")
                    })?;
                    ensure!(seen.insert(name), "duplicate row field {name:?}");
                    Ok((name.to_owned(), ShellRowExpression::parse(expression)?))
                })
                .collect::<Result<_>>()?;
            Ok(Self::Record(fields))
        } else {
            Ok(Self::Expression(ShellRowExpression::parse(source)?))
        }
    }
}

impl ShellRowProgram {
    pub fn from_arguments(arguments: &[String]) -> Result<Self> {
        if let [source] = arguments
            && let Some(body) = source
                .strip_prefix('{')
                .and_then(|source| source.strip_suffix('}'))
        {
            return body.parse();
        }
        arguments.join(" ").parse()
    }

    fn assignment(source: &str) -> Option<(&str, &str)> {
        let (name, value) = source.split_once(['=', ':'])?;
        let name = name.trim();
        let mut chars = name.chars();
        let first = chars.next()?;
        if !(first.is_ascii_alphabetic() || first == '_')
            || value.starts_with('=')
            || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return None;
        }
        Some((name, value.trim()))
    }

    pub fn admit(&self, executor: &CloudTerrastodonExecutor) -> Result<bool> {
        let uses_commands = match self {
            Self::Expression(expression) => expression.uses_commands(),
            Self::Record(fields) => fields
                .iter()
                .any(|(_, expression)| expression.uses_commands()),
        };
        ensure!(
            !uses_commands || executor.origin() != ExecutionOrigin::Agent,
            "row blocks that invoke commands require a human shell session"
        );
        Ok(uses_commands)
    }

    pub async fn evaluate(
        &self,
        scope: ShellRowScope<'_>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: Option<&AgentApprovalStore>,
        read_only: bool,
    ) -> Result<(Value, ValueProvenance)> {
        match self {
            Self::Expression(expression) => {
                expression
                    .evaluate(scope, executor, variables, rule_store, read_only)
                    .await
            }
            Self::Record(fields) => {
                let mut provenance = scope.provenance();
                let mut object = VObject::new();
                for (name, expression) in fields {
                    executor.cancellation().bail_if_cancelled()?;
                    let (value, child) = expression
                        .evaluate(scope, executor, variables, rule_store, read_only)
                        .await
                        .wrap_err_with(|| format!("evaluating {name}"))?;
                    provenance = provenance.join(&child);
                    object.insert(name.as_str(), value);
                }
                Ok((Value::from(object), provenance))
            }
        }
    }

    pub async fn evaluate_output(
        &self,
        scope: ShellRowScope<'_>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: Option<&AgentApprovalStore>,
        read_only: bool,
    ) -> Result<(CliOutput, Option<ShellPipelineShape>)> {
        match self {
            Self::Expression(expression) => {
                expression
                    .evaluate_output(scope, executor, variables, rule_store, read_only)
                    .await
            }
            Self::Record(_) => {
                let (value, p) = self
                    .evaluate(scope, executor, variables, rule_store, read_only)
                    .await?;
                Ok((CliOutput::facet(value).with_provenance(p), None))
            }
        }
    }
}

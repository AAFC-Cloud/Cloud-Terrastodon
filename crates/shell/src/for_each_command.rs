use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use crate::hidden_log_denied::HiddenLogDenied;
use crate::shell_for_each_outcome::ShellForEachOutcome;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;

/// Run a read-only pipeline once per scalar in the preceding list.
#[derive(Facet)]
pub struct ForEachCommand {
    /// Quote the child pipeline and bind each input as a whole flag value, such as --group-id={}.
    #[facet(figue::positional)]
    pub expression: String,

    /// Include the input and any individual failure alongside each result.
    #[facet(figue::named, default)]
    pub keep_errors: bool,
}

impl ForEachCommand {
    pub(crate) fn binding(token: &str) -> Option<&str> {
        let (name, value) = token.split_once('=')?;
        (name.starts_with("--") && name.len() > 2 && value == "{}").then_some(name)
    }

    pub(crate) fn template(&self) -> Result<Vec<ShellToken>> {
        let tokens = ShellTokenStream::new(&self.expression).collect::<Result<Vec<_>>>()?;
        ensure!(
            tokens.iter().any(
                |token| matches!(token, ShellToken::Literal(text) if Self::binding(text).is_some())
            ),
            "for-each requires a named value binding such as --group-id={{}}",
        );
        Ok(tokens)
    }

    pub(crate) fn prepare(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            executor.origin() != ExecutionOrigin::Agent,
            "for-each runs in a human shell session",
        );
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), true))
    }

    pub(crate) fn invoke<'a>(
        self,
        input: Option<CliOutput>,
        template: Vec<ShellToken>,
        executor: &'a CloudTerrastodonExecutor,
        variables: Option<&'a ShellVariables>,
        rule_store: &'a AgentApprovalStore,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let input = input.ok_or_else(|| eyre!("for-each requires list input"))?;
            let rows = crate::shell_scalar_list::shell_scalar_list(
                input
                    .peek_facet_rows()
                    .ok_or_else(|| eyre!("for-each requires structured list input"))?,
                executor.cancellation(),
            )?;
            let mut lineage = input.provenance().clone();
            let mut outputs = Vec::new();
            let mut outcomes = Vec::new();
            for (index, row) in rows.into_iter().enumerate() {
                executor.cancellation().bail_if_cancelled()?;
                let mut dependencies = input.provenance().clone();
                let result = Self::invoke_row(
                    &template,
                    &row,
                    executor,
                    variables,
                    &mut dependencies,
                    rule_store,
                )
                .await;
                let result = match result {
                    Ok((value, provenance)) => {
                        lineage = lineage.join(&provenance);
                        Ok(value)
                    }
                    Err(error) => {
                        // A failed stage has no output to carry the restrictions of
                        // workspace reads. Apply them to retained errors as well.
                        lineage = lineage.join(&dependencies);
                        Err(error)
                    }
                };
                executor.cancellation().bail_if_cancelled()?;
                if self.keep_errors {
                    let (output, error) = match result {
                        Ok(output) => (Some(output), None),
                        Err(error) => {
                            let message = if dependencies.has_hidden_content() {
                                "Row failed".to_owned()
                            } else {
                                format!("{error:#}")
                            };
                            (None, Some(message))
                        }
                    };
                    outcomes.push(ShellForEachOutcome {
                        input: row,
                        output,
                        error,
                    });
                } else {
                    let output = match result {
                        Ok(output) => output,
                        Err(error) if error.is::<HiddenLogDenied>() => {
                            return Err(eyre!(HiddenLogDenied));
                        }
                        Err(_) if dependencies.has_hidden_content() => {
                            eyre::bail!("for-each item {} failed", index + 1);
                        }
                        Err(error) => {
                            return Err(error.wrap_err(format!("for-each item {}", index + 1)));
                        }
                    };
                    outputs.push(output);
                }
            }
            if self.keep_errors {
                Ok(CliOutput::facet(outcomes).with_provenance(lineage))
            } else {
                Ok(CliOutput::facet(outputs).with_provenance(lineage))
            }
        })
    }

    async fn invoke_row(
        template: &[ShellToken],
        row: &Value,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        dependencies: &mut ValueProvenance,
        rule_store: &AgentApprovalStore,
    ) -> Result<(Value, ValueProvenance)> {
        let text = if let Some(text) = row.as_string() {
            text.as_str().to_owned()
        } else if row.is_number() || row.as_bool().is_some() {
            facet_json::to_string(row)?
        } else {
            return Err(eyre!("for-each inputs must be text, numbers, or booleans"));
        };
        // Bind after tokenization. Input data occupies a flag value and cannot
        // introduce a new argument, pipeline stage, or command path.
        let mut expression =
            CloudTerrastodonShellExpression::from_tokens(template.iter().map(|token| {
                Ok(match token {
                    ShellToken::Pipe => ShellToken::Pipe,
                    ShellToken::Semicolon => ShellToken::Semicolon,
                    ShellToken::Block(body) => ShellToken::Block(body.clone()),
                    ShellToken::Array(body) => ShellToken::Array(body.clone()),
                    ShellToken::Splat(reference) => ShellToken::Splat(reference.clone()),
                    ShellToken::Literal(argument) => ShellToken::Literal(
                        Self::binding(argument)
                            .map_or_else(|| argument.clone(), |name| format!("{name}={text}")),
                    ),
                })
            }))?;
        expression.inherit_row(dependencies)?;
        if let Some(variables) = variables {
            for (name, value) in variables.iter() {
                if std::iter::once(&expression)
                    .chain(&expression.following_statements)
                    .flat_map(|statement| &statement.commands)
                    .any(|stage| stage.args().reads_workspace(name))
                {
                    *dependencies = dependencies.join(value.provenance());
                }
            }
        }
        let prepared = expression
            .prepare_read_only_in(executor, None, variables, rule_store)
            .await?;
        // A failed child may have hidden an intermediate value before
        // producing an error. Only the failure path uses these dependencies.
        if !dependencies.has_hidden_content()
            && prepared
                .stages()
                .iter()
                .any(|stage| stage.will_execute && stage.command == "hide")
        {
            *dependencies = dependencies.clone().mark_hidden();
        }
        let mut row_vars = variables.map(ShellVariables::row_scope).unwrap_or_default();
        let output = prepared
            .invoke_in(
                executor,
                rule_store,
                ShellVariableAccess::Writable(&mut row_vars),
                None,
                None,
            )
            .await?;
        *dependencies = dependencies.join(output.provenance());
        let value = output.peek_facet().map(peek_to_value).transpose()?;
        let p = output.provenance().clone();
        output.into_result()?;
        value
            .map(|v| (v, p))
            .ok_or_else(|| eyre!("for-each child pipeline did not return a Facet value"))
    }
}

cloud_terrastodon_registry::register_thing!(ForEachCommand);
cloud_terrastodon_registry::register_agent_command!(
    ForEachCommand,
    ask_by_default: true,
    effects = [Read],
);
crate::register_shell_command_context!(
    ForEachCommand,
    ShellCommandContextRequirement::new::<ForEachCommand>()
        .with_required_contexts(&[ShellContextKind::ShellWorkspace]),
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn later_statements_and_workspace_failures_retain_hidden_dependencies() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                let secret = "echo private-text | hide"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .invoke(&executor)
                    .await?;
                variables.set("secret", secret)?;
                let run = async |source: &str| {
                    source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(&variables), false)
                        .await?
                        .invoke_with_variables(&executor, &variables)
                        .await
                };
                for tail in [
                    "echo leaked | info",
                    "if { value true } { echo leaked | info }",
                ] {
                    let source = format!(
                        r#"value '["1"]' | hide | for-each 'echo x | shape --depth={{}} ; {tail}'"#
                    );
                    let error = run(&source).await.unwrap_err();
                    assert!(
                        format!("{error:#}").contains("Cannot log hidden content"),
                        "{error:#}"
                    );
                }
                for tail in [
                    "$secret | from json",
                    r#"value "{\"Err\":\"private-text\"}" | hide | try"#,
                ] {
                    let source = format!(
                        "[1] | for-each --keep-errors 'echo x | shape --depth={{}} ; {tail}'"
                    );
                    let output = run(&source).await?;
                    assert!(output.provenance().has_hidden_content());
                    let outcomes = output
                        .peek_facet()
                        .unwrap()
                        .get::<Vec<ShellForEachOutcome>>()?;
                    assert_eq!(outcomes[0].error.as_deref(), Some("Row failed"));
                }
                eyre::Ok(())
            })
            .await
    }
}

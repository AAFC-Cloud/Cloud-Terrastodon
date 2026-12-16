use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use crate::shell_for_each_outcome::ShellForEachOutcome;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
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
    fn binding(token: &str) -> Option<&str> {
        let (name, value) = token.split_once('=')?;
        (name.starts_with("--") && name.len() > 2 && value == "{}").then_some(name)
    }

    fn template(&self) -> Result<Vec<ShellToken>> {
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
        self.template()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), true))
    }

    pub(crate) fn invoke<'a>(
        self,
        input: Option<CliOutput>,
        executor: &'a CloudTerrastodonExecutor,
        variables: Option<&'a ShellVariables>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let input = input.ok_or_else(|| eyre!("for-each requires list input"))?;
            let template = self.template()?;
            let rows = crate::shell_scalar_list::shell_scalar_list(
                input
                    .peek_facet_rows()
                    .ok_or_else(|| eyre!("for-each requires structured list input"))?,
                executor.cancellation(),
            )?;
            let mut outputs = Vec::new();
            let mut outcomes = Vec::new();
            for (index, row) in rows.into_iter().enumerate() {
                executor.cancellation().bail_if_cancelled()?;
                let result = Self::invoke_row(&template, &row, executor, variables).await;
                executor.cancellation().bail_if_cancelled()?;
                if self.keep_errors {
                    let (output, error) = match result {
                        Ok(output) => (Some(output), None),
                        Err(error) => (None, Some(format!("{error:#}"))),
                    };
                    outcomes.push(ShellForEachOutcome {
                        input: row,
                        output,
                        error,
                    });
                } else {
                    outputs.push(
                        result
                            .wrap_err_with(|| format!("for-each item {} ({row:?})", index + 1))?,
                    );
                }
            }
            if self.keep_errors {
                Ok(CliOutput::facet(outcomes))
            } else {
                Ok(CliOutput::facet(outputs))
            }
        })
    }

    async fn invoke_row(
        template: &[ShellToken],
        row: &Value,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<Value> {
        let text = if let Some(text) = row.as_string() {
            text.as_str().to_owned()
        } else if row.is_number() || row.as_bool().is_some() {
            facet_json::to_string(row)?
        } else {
            return Err(eyre!("for-each inputs must be text, numbers, or booleans"));
        };
        // Bind after tokenization. Input data occupies a flag value and cannot
        // introduce a new argument, pipeline stage, or command path.
        let expression =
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
        let prepared = expression.prepare_read_only(executor, None).await?;
        let mut row_vars = variables.map(ShellVariables::row_scope).unwrap_or_default();
        let output = prepared
            .invoke_with_variables_mut(executor, &mut row_vars)
            .await?;
        let value = output.peek_facet().map(peek_to_value).transpose()?;
        output.into_result()?;
        value.ok_or_else(|| eyre!("for-each child pipeline did not return a Facet value"))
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

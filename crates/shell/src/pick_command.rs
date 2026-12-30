use crate::PickRequest;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_user_input::Choice;
use cloud_terrastodon_user_input::PickError;
use cloud_terrastodon_user_input::PickerTui;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::io::IsTerminal;
use tokio::sync::oneshot;

/// Interactively choose one item from a piped collection.
#[derive(Clone, Facet)]
pub struct PickCommand {
    /// Optional prompt heading shown above the candidate items.
    #[facet(figue::positional)]
    pub prompt: Option<String>,
}

cloud_terrastodon_registry::register_thing!(PickCommand);
cloud_terrastodon_registry::register_agent_command!(PickCommand, effects = [Solicit]);
crate::register_shell_command_context!(
    PickCommand,
    ShellCommandContextRequirement::new::<PickCommand>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::InteractiveTerminal,
    ]),
);

tokio::task_local! {
    static RESPONDER: Box<dyn Fn(PickRequest) -> oneshot::Receiver<CliOutput> + Send + Sync>;
}

/// Scope an interactive `pick` handler (such as a Notebook cell picker) to `future`.
pub async fn with_pick_handler<T>(
    handler: impl Fn(PickRequest) -> oneshot::Receiver<CliOutput> + Send + Sync + 'static,
    future: impl Future<Output = T>,
) -> T {
    RESPONDER.scope(Box::new(handler), future).await
}

impl PickCommand {
    pub(crate) async fn invoke(
        self,
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        ensure!(
            executor.caller().is_human(),
            "Only a human can interactively pick a pipeline item"
        );
        let input = input.ok_or_else(|| eyre!("pick requires input from a previous command"))?;
        let request = PickRequest {
            prompt: self.prompt,
            input,
        };
        let _count = request.item_count()?;
        let mut pending_request = Some(request);
        match RESPONDER.try_with(|handler| pending_request.take().map(handler)) {
            Ok(Some(response)) => {
                let value = tokio::select! {
                    biased;
                    _ = executor.cancellation().cancelled() => return Err(eyre!("Selection cancelled")),
                    result = response => result.wrap_err("Selection dismissed")?,
                };
                Ok(value)
            }
            Ok(None) => Err(eyre!("Selection request could not be dispatched")),
            Err(_) => {
                let request = pending_request
                    .take()
                    .ok_or_else(|| eyre!("Selection request was already consumed"))?;
                Self::invoke_terminal(request, executor).await
            }
        }
    }

    async fn invoke_terminal(
        request: PickRequest,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User
                && std::io::stdin().is_terminal()
                && std::io::stderr().is_terminal(),
            "pick requires an interactive notebook or terminal"
        );
        let labels = request.terminal_labels(executor.cancellation())?;
        let choices: Vec<Choice<usize>> = labels
            .into_iter()
            .enumerate()
            .map(|(index, label)| Choice {
                key: label,
                value: index,
            })
            .collect();
        let mut picker = PickerTui::new().set_auto_accept(false);
        if let Some(prompt) = request
            .prompt
            .as_deref()
            .filter(|text| !text.trim().is_empty())
        {
            picker = picker.set_header(prompt);
        }
        match picker.pick_one(choices, executor.cancellation()).await {
            Ok(index) => request.select_index(index),
            Err(PickError::Cancelled) => Err(eyre!("Selection cancelled")),
            Err(PickError::NoChoicesProvided) => {
                Err(eyre!("pick requires at least one item to choose from"))
            }
            Err(error) => Err(eyre::Report::from(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::with_pick_handler;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellVariables;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_ollama_types::OllamaModel;
    use cloud_terrastodon_ollama_types::OllamaModelName;
    use eyre::Result;
    use jiff::Timestamp;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;
    use tokio::sync::oneshot;

    fn sample_models() -> Result<Vec<OllamaModel>> {
        let make = |name: &str, size: u64| -> Result<OllamaModel> {
            let model_name: OllamaModelName = name.parse()?;
            Ok(OllamaModel {
                name: model_name.clone(),
                model: model_name,
                modified_at: Timestamp::UNIX_EPOCH,
                size,
                digest: format!("sha256:{name}"),
                details: None,
                capabilities: Vec::new(),
                remote_model: None,
                remote_host: None,
            })
        };
        Ok(vec![
            make("llama3.2:latest", 2_000_000_000)?,
            make("qwen2.5:7b", 4_700_000_000)?,
        ])
    }

    #[tokio::test]
    async fn pick_selects_typed_record_and_feeds_downstream_select_name() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                variables.set("models", CliOutput::facet(sample_models()?))?;

                let output = with_pick_handler(
                    |request| {
                        assert_eq!(request.prompt.as_deref(), Some("Choose an Ollama model"));
                        assert_eq!(request.item_count().unwrap(), 2);
                        let (tx, rx) = oneshot::channel();
                        let chosen = request.select_index(1).unwrap();
                        let _ = tx.send(chosen);
                        rx
                    },
                    async {
                        "$models | pick \"Choose an Ollama model\" | select name"
                            .parse::<CloudTerrastodonShellExpression>()?
                            .prepare_notebook_with_variables(&executor, Some(&variables), false)
                            .await?
                            .invoke_with_variables(&executor, &variables)
                            .await
                    },
                )
                .await?;

                let chosen = output
                    .peek_facet()
                    .unwrap()
                    .innermost_peek()
                    .get::<OllamaModelName>()?;
                assert_eq!(chosen.as_str(), "qwen2.5:7b");
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn pick_rejects_empty_list_non_list_non_human_and_handles_cancellation() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let variables = ShellVariables::default();

                // Empty list fails before waiting.
                let empty_err = with_pick_handler(
                    |_| panic!("handler must not run for an empty list"),
                    async {
                        "value '[]' | pick"
                            .parse::<CloudTerrastodonShellExpression>()?
                            .prepare_notebook_with_variables(&executor, Some(&variables), false)
                            .await?
                            .invoke_with_variables(&executor, &variables)
                            .await
                    },
                )
                .await
                .unwrap_err();
                assert!(
                    format!("{empty_err:#}").contains("at least one item"),
                    "{empty_err:#}"
                );

                // Non-list fails cleanly during planning or invocation.
                let non_list_err = "echo hello | pick"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await
                    .err()
                    .expect("pick must reject non-list input");
                assert!(
                    format!("{non_list_err:#}").contains("list"),
                    "{non_list_err:#}"
                );

                // Non-human caller is rejected directly by PickCommand::invoke even if a handler is installed.
                let agent_executor = executor
                    .clone()
                    .with_caller(CallerPrincipal::AnonymousAgent);
                let agent_err = with_pick_handler(
                    |_| panic!("handler must not run for an agent caller"),
                    async {
                        super::PickCommand { prompt: None }
                            .invoke(
                                Some(CliOutput::facet(vec!["a".to_owned(), "b".to_owned()])),
                                &agent_executor,
                            )
                            .await
                    },
                )
                .await
                .unwrap_err();
                assert!(format!("{agent_err:#}").contains("human"), "{agent_err:#}");

                // Cancellation interrupts an active pick wait cleanly.
                let cancel_token = CancellationToken::new();
                let cancel_token_for_handler = cancel_token.clone();
                let cancelled = cancel_token
                    .with_async_scope(async |child_scope| {
                        let cancelling_executor = executor.with_cancellation_scope(child_scope);
                        with_pick_handler(
                            move |_request| {
                                let (_tx, rx) = oneshot::channel();
                                cancel_token_for_handler.request_cancel("user cancelled test");
                                rx
                            },
                            async {
                                "value '[\"a\",\"b\"]' | pick \"Waiting\""
                                    .parse::<CloudTerrastodonShellExpression>()?
                                    .prepare_notebook_with_variables(
                                        &cancelling_executor,
                                        Some(&variables),
                                        false,
                                    )
                                    .await?
                                    .invoke_with_variables(&cancelling_executor, &variables)
                                    .await
                            },
                        )
                        .await
                    })
                    .await
                    .unwrap_err();
                assert!(
                    format!("{cancelled:#}").contains("cancelled")
                        || format!("{cancelled:#}").contains("Cancelled"),
                    "{cancelled:#}"
                );
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn pick_help_renders_via_figue() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let output = "pick --help"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor)
                    .await?
                    .invoke(&executor)
                    .await?;
                let text = output
                    .render_styled_preview(
                        cloud_terrastodon_app::OutputFormat::Text,
                        executor.cancellation(),
                    )?
                    .unwrap_or_default();
                assert!(text.contains("pick"), "{text}");
                assert!(text.contains("PROMPT"), "{text}");
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn picked_workspace_variable_binds_into_row_map_and_preserves_provenance() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                variables.set("models", CliOutput::facet(sample_models()?))?;

                with_pick_handler(
                    |request| {
                        let (tx, rx) = oneshot::channel();
                        let _ = tx.send(request.select_index(1).unwrap());
                        rx
                    },
                    async {
                        "$model = $models | pick \"Choose an Ollama model\" | select name"
                            .parse::<CloudTerrastodonShellExpression>()?
                            .prepare_notebook_with_variables(&executor, Some(&variables), false)
                            .await?
                            .invoke_with_variables_mut(&executor, &mut variables)
                            .await
                    },
                )
                .await?;

                let mapped = "[\"one\", \"two\"] | map --stable { echo $model }"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?
                    .invoke_with_variables(&executor, &variables)
                    .await?;
                let entries = mapped
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<crate::ShellMappedEntry>>()?;
                assert_eq!(entries.len(), 2);
                assert_eq!(entries[0].value, facet_value::Value::from("qwen2.5:7b"));
                assert_eq!(entries[1].value, facet_value::Value::from("qwen2.5:7b"));

                // Hidden workspace variable propagates hidden provenance through row binding.
                let hidden = "echo secret-model | hide"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .invoke(&executor)
                    .await?;
                variables.set("secret_model", hidden)?;
                let mapped_hidden = "[\"one\"] | map { echo $secret_model }"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?
                    .invoke_with_variables(&executor, &variables)
                    .await?;
                assert!(mapped_hidden.provenance().has_hidden_content());

                // Leading '-' in a positional workspace variable cannot inject a flag.
                variables.set("flag_like", CliOutput::facet("--help".to_owned()))?;
                let rejected = "[\"one\"] | map { echo $flag_like }"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?
                    .invoke_with_variables(&executor, &variables)
                    .await;
                assert!(rejected.is_err());
                eyre::Ok(())
            })
            .await
    }
}

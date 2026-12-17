use crate::ShellCommand;
use crate::ShellMappedEntry;
use crate::ShellVariables;
use crate::bounded_stream_map::DEFAULT_STREAM_MAP_CONCURRENCY;
use crate::bounded_stream_map::drive;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_value::ShellRowValue;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_stream;
use crate::shell_stream::ShellStream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::StreamEnd;
use cloud_terrastodon_execution::StreamHistory;
use cloud_terrastodon_ollama::OllamaTurnError;
use eyre::Result;
use eyre::eyre;
use facet_reflect::Peek;
use facet_value::VObject;
use facet_value::Value;
use futures::StreamExt;
use futures::future::join_all;
use futures::stream;
use futures::stream::BoxStream;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::OnceLock;

fn turn_result(
    output: Result<CliOutput>,
    executor: &CloudTerrastodonExecutor,
) -> Result<CliOutput> {
    match output {
        Err(error) if error.downcast_ref::<OllamaTurnError>().is_some() => {
            executor.cancellation().bail_if_cancelled()?;
            tracing::warn!("Ollama turn failed; continuing with the next utterance");
            Ok(CliOutput::facet(Result::<String, String>::Err(format!(
                "{error:#}"
            ))))
        }
        other => other,
    }
}

/// Keep each cursor's transforms lazy until the admitted reader drives them.
#[derive(Default)]
pub(crate) struct StreamPipeline {
    commands: Vec<ShellCommand>,
}

impl StreamPipeline {
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
    pub fn can_queue(&self, command: Option<&ShellCommand>) -> bool {
        match command {
            Some(ShellCommand::Snapshot(_)) => return !self.is_empty(),
            Some(ShellCommand::Select(args)) if args.is_list_selector() => return false,
            Some(ShellCommand::Map(args)) if args.selection.is_list_selector() => return false,
            _ => {}
        }
        matches!(
            command,
            Some(
                ShellCommand::New(_)
                    | ShellCommand::Map(_)
                    | ShellCommand::Select(_)
                    | ShellCommand::Where(_)
                    | ShellCommand::WhereVariant(_)
                    | ShellCommand::Try(_)
                    | ShellCommand::Find(_)
                    | ShellCommand::Limit(_)
            )
        )
    }
    pub fn push(&mut self, cmd: ShellCommand) {
        self.commands.push(cmd);
    }

    // Resolve command paths once, before polling the first row. Every actual
    // invocation still binds and authorizes its concrete input at dispatch.
    fn program(
        command: &ShellCommand,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Option<Arc<ShellRowProgram>>> {
        let (program, operation) = match command {
            ShellCommand::Map(args) => (args.selection.row_program()?, args.row_operation()?),
            ShellCommand::Select(args) => (args.row_program()?, ShellRowOperation::Map),
            ShellCommand::Where(args) if !args.expression.is_empty() => {
                (Some(args.program()?), ShellRowOperation::Filter)
            }
            _ => return Ok(None),
        };
        if let Some(program) = &program {
            operation.validate(program)?;
            program.admit(executor)?;
        }
        Ok(program.map(Arc::new))
    }

    async fn evaluate_row(
        source: &Arc<ShellStream>,
        command: &ShellCommand,
        program: &ShellRowProgram,
        value: Value,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<Option<Value>> {
        let (key, item) = if matches!(command, ShellCommand::Map(args) if args.values) {
            let entry = value
                .as_object()
                .ok_or_else(|| eyre!("map --values expects an entry"))?;
            (
                entry.get("key").ok_or_else(|| eyre!("missing map key"))?,
                entry
                    .get("value")
                    .ok_or_else(|| eyre!("missing map value"))?,
            )
        } else {
            (&value, &value)
        };
        let snapshot = OnceLock::new();
        let scope = ShellRowScope::new(
            ShellRowValue::Stream {
                source,
                snapshot: &snapshot,
            },
            ShellRowValue::Dynamic(item),
            None,
        );
        if matches!(command, ShellCommand::Map(_)) {
            let output = turn_result(
                program.evaluate_output(scope, executor, variables).await,
                executor,
            )?;
            let mapped = ShellMappedEntry::materialize_result(output, executor.cancellation())?;
            let mut entry = VObject::new();
            entry.insert("key", key.clone());
            entry.insert("value", mapped);
            return Ok(Some(entry.into()));
        }
        let result = program.evaluate(scope, executor, variables).await?;
        if matches!(command, ShellCommand::Where(_)) {
            Ok(ShellRowValueExpression::truthy(&result).then_some(value))
        } else {
            Ok(Some(result))
        }
    }

    pub async fn drain(
        &mut self,
        source: &Arc<ShellStream>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        publish: bool,
    ) -> Result<CliOutput> {
        let filter = self.commands.iter().any(|cmd| {
            matches!(
                cmd,
                ShellCommand::Where(_)
                    | ShellCommand::WhereVariant(_)
                    | ShellCommand::Find(_)
                    | ShellCommand::Unique(_)
            )
        });
        let provenance = || {
            let p = source.provenance();
            if filter && p.has_hidden_content() {
                p.mark_hidden().mark_predicate_tainted()
            } else {
                p
            }
        };
        let (past, cursor) = source.history.replay_and_tail();
        let tail = stream::try_unfold(cursor, |mut cursor| async move {
            match cursor.next().await {
                Some(value) => Ok(Some((Some(value.as_ref().clone()), cursor))),
                None => match cursor.history().end() {
                    Some(StreamEnd::Failed(reason)) => Err(eyre!("upstream job failed: {reason}")),
                    _ => Ok(None),
                },
            }
        });
        let mut items: BoxStream<'_, Result<Option<Value>>> = stream::iter(
            past.into_iter()
                .map(|v| Ok(Some(v.as_ref().clone())))
                .chain([Ok(None)]),
        )
        .chain(tail)
        .boxed();
        let mut drivers = Vec::new();
        for command in &self.commands {
            match command {
                ShellCommand::New(_) => {
                    items = items
                        .skip_while(|item| std::future::ready(matches!(item, Ok(Some(_)))))
                        .boxed();
                    continue;
                }
                ShellCommand::Snapshot(_) => {
                    items = items
                        .take_while(|item| std::future::ready(!matches!(item, Ok(None))))
                        .boxed();
                    continue;
                }
                ShellCommand::Limit(args) => {
                    items = stream::unfold(
                        (items, args.count.get()),
                        |(mut input, remaining)| async move {
                            if remaining == 0 {
                                return None;
                            }
                            let row = input.next().await?;
                            let next = remaining - usize::from(matches!(row, Ok(Some(_))));
                            Some((row, (input, next)))
                        },
                    )
                    .boxed();
                    continue;
                }
                _ => {}
            }
            let (stable, limit) = if let ShellCommand::Map(args) = command {
                let selection = &args.selection;
                (
                    args.stable,
                    if selection.parallel {
                        selection
                            .throttle_limit
                            .map_or(DEFAULT_STREAM_MAP_CONCURRENCY, |n| n.get().min(64))
                    } else {
                        1
                    },
                )
            } else {
                (true, 1)
            };
            let program = Self::program(command, executor)?;
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            drivers.push(drive(
                items,
                tx,
                executor,
                limit,
                stable,
                move |child, value| {
                    let program = program.clone();
                    async move {
                        let executor = &child;
                        if let Some(projection) = command.result_projection() {
                            return projection.apply(Peek::new(&value));
                        }
                        if let Some(program) = program {
                            return Self::evaluate_row(
                                source, command, &program, value, executor, variables,
                            )
                            .await;
                        }
                        let input = Some(CliOutput::facet(vec![value]));
                        let result = match command {
                            ShellCommand::Map(args) => {
                                args.clone().invoke(input, executor, variables).await?
                            }
                            ShellCommand::Select(args) => {
                                args.clone()
                                    .invoke_in(input, executor, variables, ShellRowOperation::Map)
                                    .await?
                            }
                            ShellCommand::Find(args) => {
                                args.clone().invoke(input, executor.cancellation())?
                            }
                            _ => return Err(eyre!("unsupported live transformation")),
                        };
                        let values = shell_stream::rows(&result, executor.cancellation())?;
                        result.into_result()?;
                        eyre::ensure!(values.len() <= 1, "expected a single row transformation");
                        Ok(values.into_iter().next())
                    }
                },
            ));
            items = stream::unfold(
                rx,
                |mut rx| async move { rx.recv().await.map(|row| (row, rx)) },
            )
            .boxed();
        }
        let consume = async move {
            let mut values = VecDeque::new();
            loop {
                tokio::select! {
                    biased;
                    _ = executor.cancellation().cancelled() => return Err(eyre!("subscription cancelled")),
                    item = items.next() => match item.transpose()?{
                        None => break,
                        Some(None) => continue,
                        Some(Some(row)) => {
                            if publish {
                                shell_stream::observe(&provenance());
                                shell_stream::emit(vec![row.clone()])?;
                                }
                            if values.len() == StreamHistory::<Value>::DEFAULT_MAX_RETAINED_ITEMS { values.pop_front(); }
                            values.push_back(row);
                        }
                    }
                }
            }
            eyre::Ok(Vec::from(values))
        };
        // Consumer completion closes the downstream channel. Keep polling every stage through cleanup.
        let (result, _) = tokio::join!(consume, join_all(drivers));
        let values = result?;
        let direct = self.commands.is_empty();
        self.commands.clear();
        if direct && let Some(scalar) = source.scalar.get() {
            return Ok(scalar.clone_value().with_provenance(provenance()));
        }
        Ok(CliOutput::facet(values).with_provenance(provenance()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellPipelineShape;
    use crate::shell_stream_handle::ShellStreamHandle;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::StreamHistory;
    use facet::Facet;
    use std::time::Duration;
    use std::time::Instant;
    use teamy_cancellation::CancellationToken;
    use tokio::sync::mpsc;
    use uuid::Uuid;

    async fn cell(
        source: &str,
        variables: &mut ShellVariables,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        source
            .parse::<CloudTerrastodonShellExpression>()?
            .prepare_notebook_with_variables(executor, Some(variables), false)
            .await?
            .invoke_with_variables_mut(executor, variables)
            .await
    }

    #[tokio::test]
    async fn failed_ollama_turn_preserves_the_next_utterance() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let (tx, mut rx) = mpsc::channel(1);
                let input = stream::iter(["first", "next"])
                    .map(|text| eyre::Ok(Some(Value::from(text))))
                    .boxed();
                let work = drive(input, tx, &executor, 2, true, |child, value| async move {
                    let turn = if value == Value::from("first") {
                        Err(eyre!("model offline").wrap_err(OllamaTurnError))
                    } else {
                        Ok(CliOutput::facet(Result::<String, String>::Ok(
                            "next".into(),
                        )))
                    };
                    Ok(Some(ShellMappedEntry::materialize_result(
                        turn_result(turn, &child)?,
                        child.cancellation(),
                    )?))
                });
                let read = async {
                    let failed = rx.recv().await.unwrap()?.unwrap();
                    let next = rx.recv().await.unwrap()?.unwrap();
                    assert!(failed.as_object().unwrap().get("Err").is_some());
                    assert_eq!(
                        next.as_object().unwrap().get("Ok"),
                        Some(&Value::from("next"))
                    );
                    eyre::Ok(())
                };
                let (_, result) = tokio::join!(work, read);
                result
            })
            .await
    }
    #[tokio::test]
    async fn stream_cells_filter_match_and_fail_independently_before_completion() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_origin(ExecutionOrigin::User);
                let (writer, history) = StreamHistory::open(CancellationToken::new());
                writer.append(facet_json::from_str(
                    r#"[{"Ok":"A"},{"Err":"E"},{"Ok":"B"}]"#,
                )?)?;
                let input = Arc::new(ShellStream {
                    handle_id: Default::default(),
                    owner: cloud_terrastodon_execution::CallerPrincipal::Human,
                    revoked: Default::default(),
                    provider: Default::default(),
                    run_id: None,
                    job: Uuid::new_v4(),
                    history,
                    command: "fixture".to_owned(),
                    shape: Some(ShellPipelineShape::List(
                        std::result::Result::<String, String>::SHAPE,
                    )),
                    started: Instant::now(),
                    lineage: Default::default(),
                    scalar: OnceLock::new(),
                });
                let mut variables = ShellVariables::default();
                variables.set("heard", CliOutput::new(ShellStreamHandle(input.clone())))?;
                tokio::time::timeout(Duration::from_secs(10), async {
                    for (source, expected) in [
                        ("$heard | snapshot | count", 3),
                        ("$heard | ? | snapshot | count", 2),
                        ("$heard | snapshot | ? | count", 2),
                        ("$heard | first | ? | snapshot | count", 1),
                        ("$heard | first | match Err | snapshot | count", 0),
                        ("$heard | snapshot | match Err | first | count", 1),
                        ("$heard | new | snapshot | count", 0),
                        ("$heard | match Err | snapshot | count", 1),
                        ("$heard | ? | first | count", 1),
                    ] {
                        let output = cell(source, &mut variables, &executor).await?;
                        assert_eq!(
                            *output.peek_facet().unwrap().get::<usize>()?,
                            expected,
                            "{source}"
                        );
                    }
                    let error = cell("$heard | try", &mut variables, &executor)
                        .await
                        .err()
                        .unwrap();
                    assert!(
                        format!("{error:#}").contains("try encountered Err"),
                        "{error:#}"
                    );
                    assert!(input.history.end().is_none());
                    let sizes = cell(
                        "$heard | map --stable { $0 | snapshot | count } | select value | snapshot",
                        &mut variables,
                        &executor,
                    )
                    .await?;
                    let sizes = sizes.peek_facet().unwrap().get::<Vec<Value>>()?;
                    assert_eq!(sizes, &vec![Value::from(3u32); 3]);
                    assert!(
                        cell("$heard | try | new | snapshot", &mut variables, &executor)
                            .await
                            .is_err()
                    );
                    assert!(
                        cell("$heard | background | count", &mut variables, &executor)
                            .await
                            .is_err()
                    );
                    let rejected = shell_stream::one_shot(shell_stream::with_stream_handler(
                        |_| {},
                        cell("$heard | background", &mut variables, &executor),
                    ))
                    .await;
                    assert!(
                        format!("{:#}", rejected.err().unwrap()).contains("persistent session")
                    );
                    let mut tail = StreamPipeline::default();
                    tail.push(ShellCommand::New(crate::new_command::NewCommand {}));
                    tail.push(ShellCommand::Try(crate::try_command::TryCommand {}));
                    let waiting = tail.drain(&input, &executor, Some(&variables), false);
                    tokio::pin!(waiting);
                    assert!(futures::poll!(&mut waiting).is_pending());
                    writer.append(facet_json::from_str(r#"[{"Ok":"C"}]"#)?)?;
                    writer.finish(StreamEnd::Completed);
                    let result = waiting.await?;
                    assert_eq!(
                        result.peek_facet().unwrap().get::<Vec<Value>>()?,
                        &[Value::from("C")]
                    );
                    eyre::Ok(())
                })
                .await?
            })
            .await
    }

    #[tokio::test]
    async fn stream_background_cells_publish_before_cancellation_and_drain_afterwards() -> Result<()>
    {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_origin(ExecutionOrigin::User);
                let mut variables = ShellVariables::default();
                let (tx, mut rx) = mpsc::unbounded_channel();
                let producer = shell_stream::with_stream_handler(
                    move |handle| {
                        let _ = tx.send(handle);
                    },
                    shell_stream::run(
                        &executor,
                        variables.streams.clone(),
                        "fixture".to_owned(),
                        Some(ShellPipelineShape::List(
                            std::result::Result::<String, String>::SHAPE,
                        )),
                        |job| {
                            Box::pin(async move {
                                shell_stream::emit(facet_json::from_str(
                                    r#"[{"Ok":"A"},{"Err":"E"},{"Ok":"B"}]"#,
                                )?)?;
                                job.cancellation().cancelled().await;
                                Ok(CliOutput::facet(Vec::<Value>::new()))
                            })
                        },
                    ),
                );
                let readers = async {
                    let handle = rx.recv().await.ok_or_else(|| eyre!("no source handle"))?;
                    variables.set("heard", handle)?;
                    let mut next = variables.clone();
                    let (tx, mut rx) = mpsc::unbounded_channel();
                    let mapper = shell_stream::with_stream_handler(
                        move |handle| {
                            let _ = tx.send(handle);
                        },
                        cell(
                            "$mapped = $heard | ? | map --stable { $_ } | background",
                            &mut next,
                            &executor,
                        ),
                    );
                    let consumer = async {
                        let mapped = rx.recv().await.ok_or_else(|| eyre!("no map handle"))?;
                        variables.set("mapped", mapped)?;
                        let first =
                            cell("$mapped | select value | first", &mut variables, &executor)
                                .await?;
                        assert_eq!(
                            first.peek_facet().unwrap().get::<Vec<Value>>()?,
                            &[Value::from("A")]
                        );
                        let cancelled = cell("$heard | cancel", &mut variables, &executor).await?;
                        assert!(cancelled.peek_facet().unwrap().get::<String>().is_ok());
                        let all = cell("$mapped | select value", &mut variables, &executor).await?;
                        assert_eq!(
                            all.peek_facet().unwrap().get::<Vec<Value>>()?,
                            &[Value::from("A"), Value::from("B")]
                        );
                        assert_eq!(
                            shell_stream::handle(variables.get("heard").unwrap())
                                .unwrap()
                                .status(),
                            "Cancelled"
                        );
                        assert_eq!(
                            shell_stream::handle(variables.get("mapped").unwrap())
                                .unwrap()
                                .status(),
                            "Completed"
                        );
                        eyre::Ok(())
                    };
                    executor.join2(|_| mapper, |_| consumer).await?;
                    eyre::Ok(())
                };
                tokio::time::timeout(Duration::from_secs(10), async {
                    executor.join2(|_| producer, |_| readers).await?;
                    eyre::Ok(())
                })
                .await?
            })
            .await
    }
}

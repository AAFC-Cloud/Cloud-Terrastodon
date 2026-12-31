use crate::AgentApprovalStore;
use crate::ShellCommand;
use crate::ShellMappedEntry;
use crate::ShellVariables;
use crate::bounded_stream_map::DEFAULT_STREAM_MAP_CONCURRENCY;
use crate::bounded_stream_map::drive;
use crate::pipeline_behavior::PipelineBehavior;
use crate::shell_children::ShellChildren;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_value::ShellRowValue;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_stage_command::ShellStageCommand;
use crate::shell_stream;
use crate::shell_stream::StreamSubscription;
use crate::shell_variable_access::ShellVariableAccess;
use crate::stream_input_state::StreamInputState;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ValueProvenance;
use cloud_terrastodon_ollama::OllamaTurnError;
use eyre::Result;
use eyre::eyre;
use facet_reflect::Peek;
use facet_value::VObject;
use facet_value::Value;
use futures::StreamExt;
use futures::future::join_all;
use futures::stream;
#[cfg(test)]
use std::sync::Arc;
use std::sync::Mutex;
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
pub(crate) struct StreamPipeline {
    subscription: StreamSubscription,
    assignments: Vec<String>,
    // A downstream caller switch must not change the identity of an earlier row program.
    commands: Vec<(ShellStageCommand, CloudTerrastodonExecutor)>,
}

impl StreamPipeline {
    pub fn for_consumer(pending: Option<Self>, subscription: StreamSubscription) -> Self {
        if let Some(mut pipeline) = pending {
            pipeline.subscription = subscription;
            pipeline
        } else {
            Self {
                subscription,
                commands: Vec::new(),
                assignments: Vec::new(),
            }
        }
    }

    pub(crate) fn restrict(&mut self, lineage: &ValueProvenance) {
        self.subscription.restrict(lineage);
    }

    pub(crate) fn state(&self) -> StreamInputState {
        if self.assignments.is_empty() {
            StreamInputState::Queued
        } else {
            StreamInputState::Saving
        }
    }

    pub(crate) fn store_result(&mut self, name: &str) {
        self.assignments.push(name.to_owned());
    }

    /// Commit delayed bindings only after admission and a successful drain.
    /// Each copy carries the source receipt without retaining its control handle.
    pub(crate) async fn materialize(
        mut self,
        executor: &CloudTerrastodonExecutor,
        variables: &mut ShellVariableAccess<'_>,
        publish: bool,
        rule_store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        let names = std::mem::take(&mut self.assignments);
        if names.is_empty() {
            return self
                .drain(executor, variables.read(), publish, rule_store)
                .await;
        }
        let source = self.subscription.as_input();
        let output = self
            .drain(executor, variables.read(), publish, rule_store)
            .await?
            .with_source_receipt(&source)?;
        let workspace = variables
            .write()
            .ok_or_else(|| eyre!("Missing workspace for queued assignment"))?;
        for name in names {
            workspace.set(&name, output.clone_value())?;
        }
        Ok(output)
    }

    pub(crate) fn push(
        &mut self,
        command: ShellStageCommand,
        executor: CloudTerrastodonExecutor,
    ) -> Result<()> {
        if let ShellChildren::Rows { program, .. } = command.children()? {
            program.admit(&executor)?;
        }
        self.commands.push((command, executor));
        Ok(())
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Stream source, row program and inherited authorization are independent inputs"
    )]
    async fn evaluate_row(
        source: &StreamSubscription,
        command: &ShellCommand,
        program: &ShellRowProgram,
        value: Value,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: &AgentApprovalStore,
        read_only: bool,
    ) -> Result<(Option<Value>, ValueProvenance)> {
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
                program
                    .evaluate_output(scope, executor, variables, Some(rule_store), read_only)
                    .await
                    .map(|(output, _)| output),
                executor,
            )?;
            let (mapped, p) =
                ShellMappedEntry::materialize_result(output, executor.cancellation())?;
            let mut entry = VObject::new();
            entry.insert("key", key.clone());
            entry.insert("value", mapped);
            return Ok((Some(entry.into()), p));
        }
        let (result, p) = program
            .evaluate(scope, executor, variables, Some(rule_store), read_only)
            .await?;
        if matches!(command, ShellCommand::Where(_)) {
            Ok((ShellRowValueExpression::truthy(&result).then_some(value), p))
        } else {
            Ok((Some(result), p))
        }
    }

    pub async fn drain(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        publish: bool,
        rule_store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        let mut values = Vec::new();
        let (final_provenance, _) = self
            .drive_rows::<()>(
                executor,
                variables,
                publish,
                rule_store,
                |row| {
                    values.push(row);
                    Ok(None)
                },
                None,
            )
            .await?;
        let direct = self.commands.is_empty();
        if direct && let Some(scalar) = self.subscription.scalar() {
            return Ok(scalar.clone_value().with_provenance(final_provenance));
        }
        Ok(CliOutput::facet(values).with_provenance(final_provenance))
    }

    /// Drive all queued transforms lazily and stream extracted items to `sink` as they arrive.
    ///
    /// Sends `None` after clean upstream completion so downstream streaming providers can emit
    /// their end-of-input control. Drops `sink` without sending `None` on cancellation or error.
    pub(crate) async fn stream_into<T: Send>(
        mut self,
        executor: &CloudTerrastodonExecutor,
        variables: &mut ShellVariableAccess<'_>,
        rule_store: &AgentApprovalStore,
        sink: tokio::sync::mpsc::Sender<Option<T>>,
        mut map_item: impl FnMut(&Value) -> Option<T> + Send,
    ) -> Result<ValueProvenance> {
        let names = std::mem::take(&mut self.assignments);
        let source_input = (!names.is_empty()).then(|| self.subscription.as_input());
        let mut saved = (!names.is_empty()).then(Vec::new);
        let (final_provenance, closed_early) = self
            .drive_rows(
                executor,
                variables.read(),
                false,
                rule_store,
                |row| {
                    if let Some(saved) = &mut saved {
                        saved.push(row.clone());
                    }
                    Ok(map_item(&row))
                },
                Some(&sink),
            )
            .await?;
        if !closed_early {
            if let (Some(saved), Some(source_input)) = (saved, source_input) {
                let output = CliOutput::facet(saved)
                    .with_provenance(final_provenance.clone())
                    .with_source_receipt(&source_input)?;
                let workspace = variables
                    .write()
                    .ok_or_else(|| eyre!("Missing workspace for queued assignment"))?;
                for name in names {
                    workspace.set(&name, output.clone_value())?;
                }
            }
            tokio::select! {
                biased;
                _ = executor.cancellation().cancelled() => {
                    executor.cancellation().bail_if_cancelled()?;
                }
                _ = sink.send(None) => {}
            }
        }
        Ok(final_provenance)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Stream pipeline execution takes the executor, workspace view, publication flag, rule store, row handler, and optional sink directly"
    )]
    async fn drive_rows<T: Send>(
        &self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        publish: bool,
        rule_store: &AgentApprovalStore,
        mut on_row: impl FnMut(Value) -> Result<Option<T>> + Send,
        sink: Option<&tokio::sync::mpsc::Sender<Option<T>>>,
    ) -> Result<(ValueProvenance, bool)> {
        let source = &self.subscription;
        let filter = self
            .commands
            .iter()
            .any(|(cmd, _)| PipelineBehavior::of(cmd, true).filter());
        let children = Mutex::new(ValueProvenance::new());
        let record = &|child: &ValueProvenance| {
            let mut p = children.lock().unwrap_or_else(|e| e.into_inner());
            *p = p.join(child);
        };
        let provenance = || {
            let p = source
                .provenance()
                .join(&children.lock().unwrap_or_else(|e| e.into_inner()));
            if filter && p.has_hidden_content() {
                p.mark_hidden().mark_predicate_tainted()
            } else {
                p
            }
        };
        executor.cancellation().bail_if_cancelled()?;
        let require_complete = !self.commands.iter().any(|(stage, _)| {
            matches!(
                stage.shell_command(),
                Some(ShellCommand::New(_) | ShellCommand::Snapshot(_))
            )
        });
        let mut items = source.replay_and_tail(require_complete)?;
        let mut drivers = Vec::new();
        for (stage, executor) in &self.commands {
            let command = stage
                .shell_command()
                .ok_or_else(|| eyre!("Expected a shell stream transform"))?;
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
            let program = match stage.children()? {
                ShellChildren::Rows {
                    program, read_only, ..
                } => Some((program.clone(), *read_only)),
                _ => None,
            };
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
                        if let Some((program, read_only)) = program {
                            let (row, p) = Self::evaluate_row(
                                source, command, &program, value, executor, variables, rule_store,
                                read_only,
                            )
                            .await?;
                            record(&p);
                            return Ok(row);
                        }
                        let input = Some(
                            CliOutput::facet(vec![value]).with_provenance(source.provenance()),
                        );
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
                        record(result.provenance());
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
        let consume = async {
            // Take ownership of `items` so returning early (for example after `limit`
            // or `try` failure) immediately closes downstream channels for `drivers`.
            let mut items = items;
            let mut closed_early = false;
            loop {
                tokio::select! {
                    biased;
                    _ = executor.cancellation().cancelled() => {
                        executor.cancellation().bail_if_cancelled()?;
                        return Err(eyre!("subscription cancelled"));
                    }
                    item = items.next() => match item.transpose()? {
                        None => break,
                        Some(None) => continue,
                        Some(Some(row)) => {
                            source.check_lease()?;
                            if publish {
                                shell_stream::observe(&provenance());
                                shell_stream::emit(vec![row.clone()])?;
                            }
                            if let Some(item) = on_row(row)?
                                && let Some(sink) = sink
                            {
                                tokio::select! {
                                    biased;
                                    _ = executor.cancellation().cancelled() => {
                                        executor.cancellation().bail_if_cancelled()?;
                                        return Err(eyre!("subscription cancelled"));
                                    }
                                    sent = sink.send(Some(item)) => {
                                        if sent.is_err() {
                                            closed_early = true;
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            eyre::Ok(closed_early)
        };
        // Consumer completion closes the downstream channel. Keep polling every stage through cleanup.
        let (result, _) = tokio::join!(consume, join_all(drivers));
        let closed_early = result?;
        source.check_lease()?;
        Ok((provenance(), closed_early))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellPipelineShape;
    use crate::shell_stream::ShellStream;
    use crate::shell_stream_handle::ShellStreamHandle;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::StreamEnd;
    use cloud_terrastodon_execution::StreamHistory;
    use facet::Facet;
    use std::time::Duration;
    use teamy_cancellation::CancellationToken;
    use tokio::sync::mpsc;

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
                    Ok(Some(
                        ShellMappedEntry::materialize_result(
                            turn_result(turn, &child)?,
                            child.cancellation(),
                        )?
                        .0,
                    ))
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
    async fn finite_stream_count_is_independent_of_scrollback() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_origin(ExecutionOrigin::User);
                let mut variables = ShellVariables::default();
                let rows = StreamHistory::<Value>::DEFAULT_MAX_RETAINED_ITEMS + 17;
                for capacity in [rows, StreamHistory::<Value>::DEFAULT_MAX_RETAINED_ITEMS] {
                    let (writer, history) =
                        StreamHistory::open_bounded(CancellationToken::new(), capacity);
                    writer.append(vec![Value::from(42u32); rows])?;
                    writer.finish(StreamEnd::Completed);
                    let source = ShellStream::fixture(
                        executor.caller().clone(),
                        history,
                        Some(ShellPipelineShape::List(u32::SHAPE)),
                    );
                    variables.set("numbers", ShellStreamHandle(source).into_output())?;
                    let count = cell("$numbers | count", &mut variables, &executor).await?;
                    assert_eq!(*count.peek_facet().unwrap().get::<usize>()?, rows);

                    let limited = cell(
                        &format!("$numbers | limit {rows} | count"),
                        &mut variables,
                        &executor,
                    )
                    .await;
                    if capacity == rows {
                        assert_eq!(*limited?.peek_facet().unwrap().get::<usize>()?, rows);
                    } else {
                        assert!(format!("{:#}", limited.unwrap_err()).contains("evicted rows"));
                    }
                }
                eyre::Ok(())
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
                let input = ShellStream::fixture(
                    executor.caller().clone(),
                    history.clone(),
                    Some(ShellPipelineShape::List(
                        std::result::Result::<String, String>::SHAPE,
                    )),
                );
                let mut variables = ShellVariables::default();
                variables.set("heard", ShellStreamHandle(input.clone()).into_output())?;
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
                    assert!(history.end().is_none());
                    let sizes = cell(
                        "$heard | map --stable { $0 | snapshot | count } | select value | snapshot",
                        &mut variables,
                        &executor,
                    )
                    .await?;
                    let sizes = sizes.peek_facet().unwrap().get::<Vec<Value>>()?;
                    assert_eq!(sizes, &vec![Value::from(3u32); 3]);
                    // A later run-as agent must not re-admit a human row program as an agent.
                    let admit = async || {
                        let mut stage = "count"
                            .parse::<CloudTerrastodonShellExpression>()?
                            .review_with_inherited_input(Some(&variables))?
                            .remove(0);
                        stage.bind_metadata(
                            &executor,
                            variables.get("heard").unwrap(),
                            crate::stream_consumption::StreamConsumption::Drain,
                        )?;
                        StreamSubscription::admit(
                            &input,
                            &executor,
                            &stage.decision_for_executor(&executor),
                        )
                        .await
                    };
                    let mut queued = StreamPipeline::for_consumer(None, admit().await?);
                    let map = "map --stable { $0 | snapshot | count } | select value | snapshot"
                        .parse::<CloudTerrastodonShellExpression>()?;
                    for stage in map.commands {
                        queued.push(stage.into_args(), executor.clone())?;
                    }
                    let agent = executor.clone().with_origin(ExecutionOrigin::Agent);
                    let store = AgentApprovalStore::new(executor.cache()?.root().join("rules"));
                    let drained = queued
                        .drain(&agent, Some(&variables), false, &store)
                        .await?;
                    assert_eq!(drained.peek_facet().unwrap().get::<Vec<Value>>()?, sizes);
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
                    let mut stage = "new"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_with_inherited_input(Some(&variables))?
                        .remove(0);
                    stage.bind_metadata(
                        &executor,
                        variables.get("heard").unwrap(),
                        crate::stream_consumption::StreamConsumption::Drain,
                    )?;
                    let mut tail = StreamPipeline::for_consumer(
                        None,
                        StreamSubscription::admit(
                            &input,
                            &executor,
                            &stage.decision_for_executor(&executor),
                        )
                        .await?,
                    );
                    for stage in "new | try"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .commands
                    {
                        tail.push(stage.into_args(), executor.clone())?;
                    }
                    let waiting = tail.drain(&executor, Some(&variables), false, &store);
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
                    move |stream| {
                        tx.send(stream.handle()).unwrap();
                    },
                    shell_stream::run(
                        &executor,
                        executor.caller().clone(),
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
                        move |stream| {
                            tx.send(stream.handle()).unwrap();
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

    #[tokio::test]
    async fn published_stream_shape_preserves_mapped_projection_across_foreign_and_background()
    -> Result<()> {
        use crate::foreign_shape::ForeignShape;
        use cloud_terrastodon_ctmp::Thing;
        use std::collections::BTreeMap;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_origin(ExecutionOrigin::User);
                let mut things = BTreeMap::new();
                things.insert(
                    "core::String".to_owned(),
                    Thing::Scalar("String".to_owned()),
                );
                things.insert(
                    "transcriber::Utterance".to_owned(),
                    Thing::Record(BTreeMap::from([
                        ("text".to_owned(), "core::String".to_owned()),
                        ("speaker".to_owned(), "core::String".to_owned()),
                    ])),
                );
                things.insert(
                    "transcriber::ResultText".to_owned(),
                    Thing::Result {
                        ok: "core::String".to_owned(),
                        error: "core::String".to_owned(),
                    },
                );
                things.insert(
                    "transcriber::StreamText".to_owned(),
                    Thing::List("transcriber::ResultText".to_owned()),
                );
                things.insert(
                    "transcriber::ResultUtterance".to_owned(),
                    Thing::Result {
                        ok: "transcriber::Utterance".to_owned(),
                        error: "core::String".to_owned(),
                    },
                );
                things.insert(
                    "transcriber::StreamUtterance".to_owned(),
                    Thing::List("transcriber::ResultUtterance".to_owned()),
                );

                // Verify foreign record stream retains its record fields for column discovery.
                let utterance_stream =
                    ForeignShape::new("transcriber::Utterance".to_owned(), things.clone())
                        .into_list();
                assert_eq!(
                    utterance_stream.record_fields().as_deref(),
                    Some(&["speaker".to_owned(), "text".to_owned()][..])
                );

                for (root, expected_key_is_string) in [
                    ("transcriber::StreamText", true),
                    ("transcriber::StreamUtterance", false),
                ] {
                    let foreign = ForeignShape::new(root.to_owned(), things.clone());
                    let (writer, history) = StreamHistory::open(CancellationToken::new());
                    writer.append(facet_json::from_str(r#"[{"Ok":"hello"}]"#)?)?;
                    writer.finish(StreamEnd::Completed);
                    let source = ShellStream::fixture(
                        executor.caller().clone(),
                        history,
                        Some(ShellPipelineShape::Foreign(foreign)),
                    );
                    let mut variables = ShellVariables::default();
                    variables.set("heard", ShellStreamHandle(source).into_output())?;

                    let (tx, mut rx) = mpsc::unbounded_channel();
                    let _ = shell_stream::with_stream_handler(
                        move |published| {
                            tx.send(published).unwrap();
                        },
                        cell(
                            "$replies = $heard | ? | map --stable { $_ } | background",
                            &mut variables,
                            &executor,
                        ),
                    )
                    .await?;
                    let published = rx
                        .recv()
                        .await
                        .ok_or_else(|| eyre!("missing published stream"))?;
                    let published_shape = published
                        .shape()
                        .ok_or_else(|| eyre!("PublishedStream::shape() dropped to None"))?;
                    assert!(
                        published_shape.is_mapped_entries(),
                        "expected mapped entry shape for {root}"
                    );
                    let ShellPipelineShape::Projection { fields, list: true } = published_shape
                    else {
                        panic!("expected mapped Projection for {root}");
                    };
                    assert_eq!(fields[0].0, "key");
                    assert_eq!(fields[1].0, "value");
                    if expected_key_is_string {
                        assert!(fields[0].1.is_type::<String>());
                        assert!(fields[1].1.is_type::<String>());
                    }
                }
                eyre::Ok(())
            })
            .await
    }
}

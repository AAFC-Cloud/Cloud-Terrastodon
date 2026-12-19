use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::write_facet;
use cloud_terrastodon_execution::StreamCursor;
use cloud_terrastodon_execution::StreamEnd;
use cloud_terrastodon_shell::stream_is_result;
use cloud_terrastodon_shell::with_stream_handler;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use std::io::IsTerminal;
use std::io::Write;
use teamy_cancellation::CancellableWriter;
use teamy_cancellation::CancellationScope;
use tokio::sync::mpsc;

/// Only the terminal caller owns stdout. A subscribed stream replaces the final
/// renderer, while ordinary commands retain their custom output and exit status.
pub(crate) async fn invoke(
    invocation: impl Future<Output = Result<CliOutput>>,
    format: Option<OutputFormat>,
    cancellation: &CancellationScope,
) -> Result<CliOutput> {
    let (send, handles) = mpsc::unbounded_channel();
    let producer = with_stream_handler(
        move |value| {
            let subscription = value.subscribe().map(|cursor| {
                (
                    cursor,
                    stream_is_result(&value),
                    value.handle().default_format(),
                )
            });
            if let Err(error) = send.send(subscription) {
                tracing::warn!(%error, "Terminal stream consumer stopped");
                if let Ok((cursor, _, _)) = error.0 {
                    cursor.history().cancel();
                }
            }
        },
        invocation,
    );
    let mut out = std::io::stdout();
    let consumer = consume_streams(handles, format, out.is_terminal(), &mut out, cancellation);
    let (output, streamed) = tokio::join!(cloud_terrastodon_shell::one_shot(producer), consumer);
    let Some(errors) = streamed? else {
        return output.map(defer_result_errors);
    };
    // All accepted rows have been flushed, including those preceding a failure.
    output?.into_result()?;
    ensure!(errors == 0, "Stream contained {errors} error result(s)");
    Ok(CliOutput::none())
}

type Subscription = Result<(StreamCursor<Value>, bool, Option<OutputFormat>)>;

async fn consume_streams(
    mut handles: mpsc::UnboundedReceiver<Subscription>,
    format: Option<OutputFormat>,
    terminal: bool,
    out: &mut impl Write,
    cancellation: &CancellationScope,
) -> Result<Option<usize>> {
    let mut errors = None;
    while let Some(subscription) = handles.recv().await {
        let (mut cursor, result_items, default) = subscription?;
        let status = write_stream(
            &mut cursor,
            result_items,
            format.filter(|f| *f != OutputFormat::Auto).or(default),
            terminal,
            out,
            cancellation,
        )
        .await;
        if status.is_err() {
            cursor.history().cancel();
        }
        *errors.get_or_insert(0) += status?;
    }
    Ok(errors)
}

/// Apply the same terminal policy to a finite typed result. Never search
/// arbitrarily nested payloads or interpret a record's field named Err.
fn defer_result_errors(output: CliOutput) -> CliOutput {
    if output.is_failure() {
        return output;
    }
    let Some(value) = output.peek_facet_rows() else {
        return output;
    };
    let failed = if let Ok(result) = value.into_result() {
        result.err().is_some()
    } else if let Ok(list) = value.into_list_like()
        && matches!(list.def().t().def, facet::Def::Result(_))
    {
        list.iter()
            .any(|row| row.into_result().is_ok_and(|result| result.err().is_some()))
    } else {
        false
    };
    if failed {
        output.with_result(Err(eyre!("Command returned an error result")))
    } else {
        output
    }
}

/// Flush each complete item before waiting for the next one. No lock or borrow
/// of a producer's history survives a write.
async fn write_stream(
    cursor: &mut StreamCursor<Value>,
    result_items: bool,
    format: Option<OutputFormat>,
    terminal: bool,
    writer: &mut impl Write,
    cancellation: &CancellationScope,
) -> Result<usize> {
    let document = format == Some(OutputFormat::Json);
    let format = OutputFormat::resolve(format, terminal);
    let mut writer = CancellableWriter::new(writer, cancellation);
    let mut first = true;
    let mut errors = 0;
    if document {
        writer.write_all(b"[")?;
    }
    loop {
        let row = tokio::select! {
            _ = cancellation.cancelled() => return Err(eyre!("Terminal stream cancelled")),
            row = cursor.next() => row,
        };
        let Some(row) = row else { break };
        cancellation.bail_if_cancelled()?;
        if result_items
            && row
                .as_object()
                .is_some_and(|o| o.len() == 1 && o.get("Err").is_some())
        {
            errors += 1;
        }
        if document && !first {
            writer.write_all(b",")?;
        }
        if format == OutputFormat::Json {
            facet_json::to_writer_std(&mut writer, row.as_ref())?;
        } else {
            write_facet(row.as_ref(), format, &mut writer, cancellation)?;
        }
        if !document {
            writeln!(writer)?;
        }
        writer.flush()?;
        first = false;
    }
    if document {
        writeln!(writer, "]")?;
        writer.flush()?;
    }
    match cursor.history().end() {
        Some(StreamEnd::Completed) => Ok(errors),
        Some(StreamEnd::Cancelled) => Err(eyre!("Stream cancelled")),
        Some(StreamEnd::Failed(reason)) => Err(eyre!(reason)),
        None => Err(eyre!("Stream ended without a terminal outcome")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::StreamHistory;
    use facet_value::VObject;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn drains_two_subscriptions_and_cancels_quiet_tail() -> Result<()> {
        let token = CancellationToken::new();
        let mut bytes = Vec::new();
        let result = token
            .with_async_scope(async |scope| {
                let (tx, rx) = mpsc::unbounded_channel();
                for number in [1_u32, 2] {
                    let (producer, history) = StreamHistory::open(CancellationToken::new());
                    producer.append(vec![Value::from(number)])?;
                    producer.finish(StreamEnd::Completed);
                    tx.send(Ok((history.subscribe(), false, None))).unwrap();
                }
                let (_producer, quiet) = StreamHistory::open(CancellationToken::new());
                tx.send(Ok((quiet.subscribe(), false, None))).unwrap();
                drop(tx);
                let work = consume_streams(rx, None, false, &mut bytes, &scope);
                tokio::pin!(work);
                assert!(futures::poll!(work.as_mut()).is_pending());
                token.request_cancel("quiet stream");
                assert!(futures::poll!(work.as_mut()).is_ready());
                eyre::Ok(())
            })
            .await;
        if let Err(error) = result {
            assert!(
                error
                    .downcast_ref::<teamy_cancellation::CancellationError>()
                    .is_some()
            );
        }
        assert_eq!(bytes, b"1\n2\n");
        Ok(())
    }

    #[tokio::test]
    async fn one_shot_rejects_background_before_publishing() -> Result<()> {
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CloudTerrastodonExecutor;
        use cloud_terrastodon_execution::ExecutionOrigin;
        use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
        use cloud_terrastodon_shell::ShellVariables;
        use std::sync::Arc;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                )
                .with_origin(ExecutionOrigin::User);
                let mut variables = ShellVariables::default();
                let prepared = "echo hello | background"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?;
                let result = invoke(
                    prepared.invoke_with_variables_mut(&executor, &mut variables),
                    None,
                    &scope,
                )
                .await;
                assert!(format!("{:#}", result.err().unwrap()).contains("persistent session"));
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn stream_terminal_json_lines_preserve_order_and_defer_error_status() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let (producer, history) = StreamHistory::open(CancellationToken::new());
                let samples = [
                    r#"{"Ok":"first\nline"}"#,
                    r#"{"Err":"second"}"#,
                    r#"{"Ok":{"Err":"nested"}}"#,
                ];
                let tagged = |tag: &str, payload: Value| {
                    let mut object = VObject::new();
                    object.insert(tag, payload);
                    Value::from(object)
                };
                producer.append(vec![
                    tagged("Ok", Value::from("first\nline")),
                    tagged("Err", Value::from("second")),
                ])?;
                producer.append(vec![tagged("Ok", tagged("Err", Value::from("nested")))])?;
                producer.finish(StreamEnd::Completed);
                let mut bytes = Vec::new();
                let errors = write_stream(
                    &mut history.subscribe(),
                    true,
                    None,
                    false,
                    &mut bytes,
                    &scope,
                )
                .await?;
                assert_eq!(errors, 1);
                let lines = String::from_utf8(bytes)?;
                assert_eq!(lines.lines().collect::<Vec<_>>(), samples);
                let mut document = Vec::new();
                let errors = write_stream(
                    &mut history.subscribe(),
                    false,
                    Some(OutputFormat::Json),
                    false,
                    &mut document,
                    &scope,
                )
                .await?;
                assert_eq!(errors, 0);
                assert_eq!(
                    String::from_utf8(document)?,
                    format!("[{}]\n", samples.join(","))
                );
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn stream_terminal_flushes_before_close_and_keeps_failed_prefix() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let (producer, history) = StreamHistory::open(CancellationToken::new());
                let mut cursor = history.subscribe();
                let mut bytes = Vec::new();
                producer.append(vec![Value::from(1_u32)])?;
                {
                    let stream = write_stream(&mut cursor, false, None, false, &mut bytes, &scope);
                    tokio::pin!(stream);
                    assert!(futures::poll!(stream.as_mut()).is_pending());
                }
                assert_eq!(bytes, b"1\n");
                producer.finish(StreamEnd::Failed("page two".into()));
                assert!(
                    write_stream(
                        &mut history.subscribe(),
                        false,
                        Some(OutputFormat::Json),
                        false,
                        &mut bytes,
                        &scope
                    )
                    .await
                    .is_err()
                );
                assert_eq!(bytes, b"1\n[1]\n");
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn stream_terminal_keeps_ordinary_scalar_and_reports_only_top_level_errors() -> Result<()>
    {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let plain = invoke(async { Ok(CliOutput::facet(5_u32)) }, None, &scope).await?;
                assert_eq!(plain.render(None, false, &scope)?.as_deref(), Some("5"));
                let mixed = CliOutput::facet(vec![Ok(1_u32), Err(2_u32), Ok(3_u32)]);
                let checked = defer_result_errors(mixed);
                assert!(checked.has_value());
                assert!(checked.is_failure());
                let nested = CliOutput::facet(vec![vec![Result::<u32, u32>::Err(2)]]);
                assert!(!defer_result_errors(nested).is_failure());
                Ok(())
            })
            .await
    }
}

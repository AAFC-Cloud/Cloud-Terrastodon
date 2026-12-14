use crate::ShellPipelineShape;
use crate::shell_stream_handle::ShellStreamHandle;
use cloud_terrastodon_app::{CliOutput, CliOutputValue, OutputFormat};
use cloud_terrastodon_execution::{
    CloudTerrastodonExecutor, StreamEnd, StreamHistory, StreamWriter,
};
use eyre::{Result, ensure, eyre};
use facet_value::Value;
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use tokio::sync::oneshot;
use uuid::Uuid;

pub(crate) type StreamIndex = Arc<Mutex<Vec<Weak<ShellStream>>>>;

pub(crate) struct ShellStream {
    pub provider: Arc<crate::provider_control::ProviderControl>,
    pub run_id: Option<String>,
    pub job: Uuid,
    pub history: Arc<StreamHistory<Value>>,
    pub shape: Option<ShellPipelineShape>,
    pub command: String,
    pub started: Instant,
    pub scalar: OnceLock<CliOutput>,
}

tokio::task_local! {
    static HANDLER: Box<dyn Fn(CliOutput)+Send+Sync>;
    static LIVE: StreamWriter<Value>;
    static IN_ROW: ();
    static PROVIDER: Arc<crate::provider_control::ProviderControl>;
}

/// A nested invocation returns data to its row. Only the outer transformation
/// can append to the enclosing job's history.
pub(crate) async fn in_row<T>(future: impl Future<Output = T>) -> T {
    IN_ROW.scope((), future).await
}

pub async fn with_stream_handler<T>(
    handler: impl Fn(CliOutput) + Send + Sync + 'static,
    future: impl Future<Output = T>,
) -> T {
    HANDLER.scope(Box::new(handler), future).await
}

pub(crate) fn has_handler() -> bool {
    HANDLER.try_with(|_| ()).is_ok() && LIVE.try_with(|_| ()).is_err()
}

/// Deliver a domain event batch to a live shell. Standalone callers receive the typed batch.
pub(crate) fn emit_events(output: &CliOutput, scope: &CancellationScope) -> Result<bool> {
    if LIVE.try_with(|_| ()).is_err() || IN_ROW.try_with(|_| ()).is_ok() {
        return Ok(false);
    }
    emit(rows(output, scope)?)?;
    Ok(true)
}

pub(crate) fn emit(rows: Vec<Value>) -> Result<()> {
    if IN_ROW.try_with(|_| ()).is_ok() {
        return Ok(());
    }
    if let Ok(result) = LIVE.try_with(|writer| writer.append(rows)) {
        result?;
    }
    Ok(())
}

pub(crate) fn rows(output: &CliOutput, scope: &CancellationScope) -> Result<Vec<Value>> {
    let Some(value) = output.peek_facet_rows() else {
        return Ok(Vec::new());
    };
    if value.into_list_like().is_ok() || value.get::<Value>().is_ok_and(|v| v.as_array().is_some())
    {
        crate::shell_scalar_list::shell_list_values(value, scope)
    } else {
        Ok(vec![
            crate::result_projection::ResultProjection::materialize(value)?,
        ])
    }
}

pub(crate) async fn run<'a>(
    executor: &'a CloudTerrastodonExecutor,
    index: StreamIndex,
    command: String,
    shape: Option<ShellPipelineShape>,
    run: impl FnOnce(
        CloudTerrastodonExecutor,
    ) -> cloud_terrastodon_execution::ExecutionFuture<'a, CliOutput>,
) -> Result<CliOutput> {
    let provider = PROVIDER.try_with(Arc::clone).unwrap_or_default();
    let control = provider.clone();
    let (tx, rx) = oneshot::channel::<StreamWriter<Value>>();
    let (token, task) = executor
        .cancellation()
        .with_async_child_scope(|scope| async move {
            let writer = rx.await?;
            let inner = executor.with_cancellation_scope(scope);
            let result = LIVE.scope(
                writer,
                cloud_terrastodon_execution::with_page_handler(emit, run(inner)),
            );
            tokio::pin!(result);
            let value = PROVIDER.scope(control, result.as_mut()).await;
            let writer = result
                .as_mut()
                .take_value()
                .ok_or_else(|| eyre!("missing stream writer"))?;
            eyre::Ok((value, writer))
        });
    let (writer, history) = StreamHistory::open(token.clone());
    let shared = Arc::new(ShellStream {
        provider,
        run_id: executor.scope_context().cell_run_id.clone(),
        job: Uuid::new_v4(),
        history,
        command,
        shape,
        started: Instant::now(),
        scalar: OnceLock::new(),
    });
    {
        let mut entries = index
            .lock()
            .map_err(|_| eyre!("stream index unavailable"))?;
        entries.retain(|entry| entry.strong_count() > 0);
        entries.push(Arc::downgrade(&shared));
    }
    HANDLER.try_with(|handler| handler(CliOutput::new(ShellStreamHandle(shared.clone()))))?;
    tx.send(writer)
        .map_err(|_| eyre!("failed to start producer"))?;
    let weak = Arc::downgrade(&shared);
    drop(shared);
    let (result, writer) = task.await?;
    let Some(shared) = weak.upgrade() else {
        writer.finish(StreamEnd::Cancelled);
        return Ok(CliOutput::none());
    };
    if token.is_cancelled() {
        writer.finish(StreamEnd::Cancelled);
        return Ok(shared.snapshot());
    }
    match result {
        Ok(output) if !output.is_failure() => {
            if shared.history.is_empty() {
                writer.append(rows(&output, executor.cancellation())?)?;
                let _ = shared.scalar.set(output.clone_value());
            }
            writer.finish(StreamEnd::Completed);
            Ok(output)
        }
        result => {
            let error = result
                .as_ref()
                .err()
                .map(|err| format!("{err:#}"))
                .unwrap_or_else(|| "Command failed".into());
            writer.finish(StreamEnd::Failed(error));
            result
        }
    }
}

impl ShellStream {
    pub(crate) fn snapshot(&self) -> CliOutput {
        self.scalar
            .get()
            .map(CliOutput::clone_value)
            .unwrap_or_else(|| {
                CliOutput::facet(
                    self.history
                        .snapshot()
                        .iter()
                        .map(|v| v.as_ref().clone())
                        .collect::<Vec<Value>>(),
                )
            })
    }
    pub(crate) fn status(&self) -> &'static str {
        match self.history.end() {
            None => "Running",
            Some(StreamEnd::Completed) => "Completed",
            Some(StreamEnd::Failed(_)) => "Failed",
            Some(StreamEnd::Cancelled) => "Cancelled",
        }
    }
}

impl CliOutputValue for ShellStreamHandle {
    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        scope: &CancellationScope,
    ) -> Result<()> {
        if let Some(text) = self.0.snapshot().render(Some(format), false, scope)? {
            writer.write_all(text.as_bytes())?;
        }
        Ok(())
    }
}

pub(crate) fn handle(value: &CliOutput) -> Option<&Arc<ShellStream>> {
    value
        .renderer::<ShellStreamHandle>()
        .map(|handle| &handle.0)
}

/// Number of logical items published so far, without copying the history.
pub fn stream_len(value: &CliOutput) -> Option<usize> {
    Some(handle(value)?.history.len())
}

/// One timestamp per logical item in the requested snapshot prefix. Batches
/// appended after that snapshot cannot change its arrival metadata.
pub fn stream_arrival_times(value: &CliOutput, count: usize) -> Vec<jiff::Timestamp> {
    let Some(stream) = handle(value) else {
        return Vec::new();
    };
    if stream.scalar.get().is_some() || count == 0 || count > stream.history.len() {
        return Vec::new();
    }
    stream
        .history
        .batches()
        .iter()
        .flat_map(|batch| std::iter::repeat_n(batch.received_at, batch.values.len()))
        .take(count)
        .collect()
}

pub fn stream_snapshot(value: &CliOutput) -> Result<Option<CliOutput>> {
    Ok(handle(value).map(|s| s.snapshot()))
}

pub(crate) fn progress(items: u64, bytes: u64) {
    if IN_ROW.try_with(|_| ()).is_err() {
        let _ = LIVE.try_with(|writer| writer.progress(items, bytes));
    }
}

pub fn stream_progress(value: &CliOutput) -> Option<String> {
    let stream = handle(value)?;
    let count = stream.history.len();
    let elapsed = stream.started.elapsed().as_secs_f64();
    let mut message = format!(
        "{} · {count} items · {:.1} items/s",
        stream.status(),
        count as f64 / elapsed.max(0.001)
    );
    if let Some((_, bytes)) = stream.history.progress() {
        let kib = bytes as f64 / 1024.0;
        message.push_str(&format!(
            " · {kib:.2} KiB · {:.2} KiB/s",
            kib / elapsed.max(0.001)
        ));
    }
    Some(message)
}

pub(crate) fn snapshot(input: Option<CliOutput>) -> Result<CliOutput> {
    let value = input.ok_or_else(|| eyre!("snapshot requires input"))?;
    Ok(stream_snapshot(&value)?.unwrap_or(value))
}

pub(crate) fn cancel(input: Option<CliOutput>) -> Result<CliOutput> {
    let stream = input
        .as_ref()
        .and_then(handle)
        .ok_or_else(|| eyre!("cancel requires a stream handle"))?;
    stream.history.cancel();
    Ok(CliOutput::facet(stream.history.id().to_string()))
}

pub(crate) fn new_items(input: Option<CliOutput>) -> Result<CliOutput> {
    ensure!(
        input.as_ref().and_then(handle).is_some(),
        "new requires a stream"
    );
    input.ok_or_else(|| eyre!("new requires input"))
}

/// Replay every accepted item, then follow subsequent batches until closure.
pub fn subscribe(value: &CliOutput) -> Option<cloud_terrastodon_execution::StreamCursor<Value>> {
    Some(handle(value)?.history.subscribe())
}

/// Determine the item contract without inspecting user data. A record with
/// an Err field does not imply a failed command.
pub fn stream_is_result(value: &CliOutput) -> bool {
    let Some(shape) = handle(value).and_then(|stream| stream.shape.as_ref()) else {
        return false;
    };
    let item = match shape {
        ShellPipelineShape::Foreign(foreign) => return foreign.has_result_items(),
        ShellPipelineShape::Projection { .. } => return false,
        ShellPipelineShape::List(item) => *item,
        ShellPipelineShape::Reflected {
            value,
            pipeline_rows,
        } => pipeline_rows.unwrap_or(*value),
        ShellPipelineShape::Serialized(value) => *value,
    };
    let Some(item) = ShellPipelineShape::innermost(item) else {
        return false;
    };
    let item = if matches!(shape, ShellPipelineShape::List(_)) {
        item
    } else {
        ShellPipelineShape::item(item).unwrap_or(item)
    };
    ShellPipelineShape::innermost(item).is_some_and(|row| matches!(row.def, facet::Def::Result(_)))
}

pub fn can_force_terminate(value: &CliOutput) -> bool {
    handle(value).is_some_and(|stream| stream.provider.available())
}

pub fn force_terminate(value: &CliOutput) -> bool {
    handle(value).is_some_and(|stream| stream.provider.terminate())
}

pub(crate) async fn supervise_provider<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    if let Ok(control) = PROVIDER.try_with(Arc::clone) {
        control.supervise(work).await
    } else {
        work.await
    }
}

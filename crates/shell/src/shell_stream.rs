use crate::ShellPipelineShape;
use crate::shell_stream_handle::ShellStreamHandle;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliOutputValue;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandleId;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::StreamEnd;
use cloud_terrastodon_execution::StreamHistory;
use cloud_terrastodon_execution::StreamWriter;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::Weak;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use tokio::sync::oneshot;
use uuid::Uuid;

mod published_stream;
pub use published_stream::PublishedStream;
mod stream_cardinality;
pub(crate) use stream_cardinality::StreamCardinality;
mod stream_selection;
mod stream_subscription;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use std::sync::atomic::Ordering;
pub(crate) use stream_subscription::StreamSubscription;
pub(crate) type StreamIndex = Arc<Mutex<Vec<Weak<ShellStream>>>>;

pub(crate) struct ShellStream {
    #[cfg(test)]
    pub(crate) cursors: Mutex<Vec<CallerPrincipal>>,
    handle_id: LiveHandleId,
    owner: CallerPrincipal,
    revoked: AtomicBool,
    provider: Arc<crate::provider_control::ProviderControl>,
    run_id: Option<String>,
    pub job: Uuid,
    history: Arc<StreamHistory<Value>>,
    pub shape: Option<ShellPipelineShape>,
    command: String,
    started: Instant,
    lineage: Arc<Mutex<ValueProvenance>>,
    scalar: OnceLock<CliOutput>,
}

tokio::task_local! {
    static HANDLER: Box<dyn Fn(PublishedStream)+Send+Sync>;
    static LIVE: (StreamWriter<Value>,Arc<Mutex<ValueProvenance>>);
    static IN_ROW: ();
    static PROVIDER: Arc<crate::provider_control::ProviderControl>;
}

/// A nested invocation returns data to its row. Only the outer transformation
/// can append to the enclosing job's history.
pub(crate) async fn in_row<T>(future: impl Future<Output = T>) -> T {
    IN_ROW.scope((), future).await
}

pub(crate) fn inside_row() -> bool {
    IN_ROW.try_with(|_| ()).is_ok()
}

pub async fn with_stream_handler<T>(
    handler: impl Fn(PublishedStream) + Send + Sync + 'static,
    future: impl Future<Output = T>,
) -> T {
    HANDLER.scope(Box::new(handler), future).await
}

tokio::task_local! {static ONE_SHOT: ();}
pub async fn one_shot<T>(work: impl Future<Output = T>) -> T {
    ONE_SHOT.scope((), work).await
}
pub(crate) fn persistent_handler() -> bool {
    has_handler() && ONE_SHOT.try_with(|_| ()).is_err()
}
pub(crate) fn has_handler() -> bool {
    HANDLER.try_with(|_| ()).is_ok() && LIVE.try_with(|_| ()).is_err()
}

/// Deliver a domain event batch to a live shell. Standalone callers receive the typed batch.
pub(crate) fn emit_events(output: &CliOutput, scope: &CancellationScope) -> Result<bool> {
    if LIVE.try_with(|_| ()).is_err() || IN_ROW.try_with(|_| ()).is_ok() {
        return Ok(false);
    }
    observe(output.provenance());
    emit(rows(output, scope)?)?;
    Ok(true)
}

pub(crate) fn observe(provenance: &ValueProvenance) {
    let _ = LIVE.try_with(|(_, lineage)| {
        let mut current = lineage.lock().unwrap_or_else(|e| e.into_inner());
        *current = current.join(provenance);
    });
}
pub(crate) fn emit(rows: Vec<Value>) -> Result<()> {
    if IN_ROW.try_with(|_| ()).is_ok() {
        return Ok(());
    }
    if let Ok(result) = LIVE.try_with(|(writer, _)| writer.append(rows)) {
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
    owner: CallerPrincipal,
    index: StreamIndex,
    command: String,
    shape: Option<ShellPipelineShape>,
    run: impl FnOnce(
        CloudTerrastodonExecutor,
    ) -> cloud_terrastodon_execution::ExecutionFuture<'a, CliOutput>,
) -> Result<CliOutput> {
    let provider = Arc::new(crate::provider_control::ProviderControl::default());
    let control = provider.clone();
    let lineage = Arc::new(Mutex::new(ValueProvenance::new()));
    let active = lineage.clone();
    let (tx, rx) = oneshot::channel::<StreamWriter<Value>>();
    let (token, task) = executor
        .cancellation()
        .with_async_child_scope(|scope| async move {
            let writer = rx.await?;
            let inner = executor.with_cancellation_scope(scope);
            let result = LIVE.scope(
                (writer, active),
                cloud_terrastodon_execution::with_page_handler(emit, run(inner)),
            );
            tokio::pin!(result);
            let value = PROVIDER.scope(control, result.as_mut()).await;
            let writer = result
                .as_mut()
                .take_value()
                .ok_or_else(|| eyre!("missing stream writer"))?;
            eyre::Ok((value, writer.0))
        });
    let (writer, history) = StreamHistory::open(token.clone());
    let shared = Arc::new(ShellStream {
        #[cfg(test)]
        cursors: Default::default(),
        handle_id: LiveHandleId::new(),
        owner,
        revoked: AtomicBool::new(false),
        provider,
        run_id: executor.scope_context().cell_run_id.clone(),
        job: Uuid::new_v4(),
        history,
        command,
        shape,
        started: Instant::now(),
        lineage,
        scalar: OnceLock::new(),
    });
    {
        let mut entries = index
            .lock()
            .map_err(|error| eyre!("stream index unavailable: {error}"))?;
        entries.retain(|entry| entry.strong_count() > 0);
        entries.push(Arc::downgrade(&shared));
    }
    {
        let handle: Arc<dyn LiveHandle> = shared.clone();
        executor.live_handles().register(&handle);
        *shared
            .provider
            .handle
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Arc::downgrade(&handle));
    }
    HANDLER.try_with(|handler| handler(PublishedStream(shared.clone())))?;
    ensure!(
        tx.send(writer).is_ok(),
        "Stream producer dropped its startup channel"
    );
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
            {
                let mut current = shared.lineage.lock().unwrap_or_else(|e| e.into_inner());
                *current = current.join(output.provenance());
            }
            if shared.history.is_empty() {
                writer.append(rows(&output, executor.cancellation())?)?;
                ensure!(
                    shared.scalar.set(output.clone_value()).is_ok(),
                    "Stream producer already published its terminal value"
                );
            }
            writer.finish(StreamEnd::Completed);
            Ok(output.with_provenance(shared.provenance()))
        }
        result => {
            // Subscribers may receive the terminal reason before their
            // own stage has acquired the final producer provenance.
            let error = match &result {
                Err(error) if !shared.provenance().has_hidden_content() => format!("{error:#}"),
                _ => "Command failed".to_owned(),
            };
            writer.finish(StreamEnd::Failed(error));
            result
        }
    }
}

impl ShellStream {
    #[cfg(test)]
    pub(crate) fn fixture(
        owner: CallerPrincipal,
        history: Arc<StreamHistory<Value>>,
        shape: Option<ShellPipelineShape>,
    ) -> Arc<Self> {
        Arc::new(Self {
            cursors: Default::default(),
            handle_id: LiveHandleId::new(),
            owner,
            revoked: Default::default(),
            provider: Default::default(),
            run_id: None,
            job: Uuid::new_v4(),
            history,
            shape,
            command: "fixture".into(),
            started: Instant::now(),
            scalar: Default::default(),
            lineage: Default::default(),
        })
    }

    pub(crate) fn provenance(&self) -> ValueProvenance {
        self.lineage
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn snapshot(&self) -> CliOutput {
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
            .with_provenance(self.provenance())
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

// Row views and the original output must register the same Arc allocation.
impl LiveHandle for ShellStream {
    fn handle_id(&self) -> LiveHandleId {
        self.handle_id
    }
    fn descriptor(&self) -> ResourceDescriptor {
        use ResourceCapabilityRight::Control;
        use ResourceCapabilityRight::Read;
        use ResourceCapabilityRight::Subscribe;
        let revoked = self.revoked.load(Ordering::Acquire);
        ResourceDescriptor {
            kind: ResourceKind::LiveStreamHandle,
            id: self.history.id().to_string(),
            owner: self.owner.clone(),
            live_handle_id: Some(self.handle_id),
            generation: u64::from(revoked),
            rights: vec![Read, Subscribe, Control],
            required_rights: vec![],
            revoked,
            label: Some(self.command.clone()),
        }
    }
    fn revoke(&self) {
        if !self.revoked.swap(true, Ordering::AcqRel) {
            self.history.cancel();
            self.provider.terminate();
        }
    }
    fn receipt_summary(&self) -> String {
        format!("Stream {}", self.history.id())
    }
}

impl ShellStream {
    /// Check the exact producer and rights again after asynchronous review.
    async fn admit_access(
        &self,
        executor: &CloudTerrastodonExecutor,
        request: &OperationAuthorizationDecisionRequest,
        rights: Vec<ResourceCapabilityRight>,
    ) -> Result<()> {
        let mut expected = self.descriptor();
        expected.required_rights = rights;
        ensure!(
            request
                .referenced_resources()
                .any(|resource| resource == &expected),
            "Stream operation must include the requested rights on its source"
        );
        crate::pipeline_authorization::admit_direct(executor, request).await?;
        ensure!(
            executor
                .live_handles()
                .is_valid_lease(self.handle_id, expected.generation),
            "Stream revoked during review"
        );
        Ok(())
    }

    /// A fork copies data into another workspace. Use the same admission as an
    /// explicit snapshot and never transfer a live lease to the child.
    pub(crate) async fn snapshot_for_fork(
        &self,
        input: &CliOutput,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(CliOutput, CliOutput)> {
        self.admit_access(
            executor,
            &fork_snapshot_request(input, executor)?,
            vec![ResourceCapabilityRight::Read],
        )
        .await?;
        let values = self
            .history
            .snapshot()
            .iter()
            .map(|v| v.as_ref().clone())
            .collect::<Vec<_>>();
        let mut job = self.summary();
        job.items = values.len();
        job.state = "Closed (snapshot from parent)".into();
        let lineage = self.provenance().join(input.provenance());
        Ok((
            CliOutput::facet(values).with_provenance(lineage.clone()),
            CliOutput::facet(job).with_provenance(lineage),
        ))
    }

    fn summary(&self) -> crate::job_summary::JobSummary {
        crate::job_summary::JobSummary {
            cell_run: self.run_id.clone(),
            batches: self.history.batches().len(),
            job: self.job.to_string(),
            stream: self.history.id().to_string(),
            command: self.command.clone(),
            state: self.status().to_owned(),
            items: self.history.len(),
        }
    }
}

pub(crate) fn fork_snapshot_request(
    input: &CliOutput,
    executor: &CloudTerrastodonExecutor,
) -> Result<OperationAuthorizationDecisionRequest> {
    let args = crate::snapshot_command::SnapshotCommand {};
    let command = crate::AgentShellCommand::for_args(&args)?;
    let mut stage = command.stage(
        command.name.clone(),
        Default::default(),
        Some(facet_reflect::Peek::new(&args)),
        None,
        None,
    );
    stage.begin_attempt();
    stage.bind_metadata(
        executor,
        input,
        crate::stream_consumption::StreamConsumption::Forward,
    )?;
    Ok(stage.decision_for_executor(executor))
}

impl CliOutputValue for ShellStreamHandle {
    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        scope: &CancellationScope,
    ) -> Result<()> {
        // Formatting a workspace handle has no authenticated executor. Only the
        // publisher's host view or an admitted snapshot may reveal its rows.
        let receipt = CliOutput::facet(self.0.receipt_summary());
        if let Some(text) = receipt.render(Some(format), false, scope)? {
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

/// Arrival times for the retained prefix. Evicted rows have no arrival metadata.
pub fn stream_arrival_times(value: &PublishedStream, count: usize) -> Vec<jiff::Timestamp> {
    let stream = &value.0;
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

pub(crate) fn progress(items: u64, bytes: u64) {
    if IN_ROW.try_with(|_| ()).is_err() {
        let _ = LIVE.try_with(|(writer, _)| writer.progress(items, bytes));
    }
}

pub fn stream_progress(value: &PublishedStream) -> String {
    let stream = &value.0;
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
    message
}

pub(crate) async fn snapshot(
    input: Option<CliOutput>,
    executor: &CloudTerrastodonExecutor,
) -> Result<CliOutput> {
    let value = input.ok_or_else(|| eyre!("snapshot requires input"))?;
    let request = executor
        .stage_request()
        .ok_or_else(|| eyre!("Missing snapshot request"))?;
    if let Some(stream) = handle(&value) {
        stream
            .admit_access(executor, request, vec![ResourceCapabilityRight::Read])
            .await?;
        Ok(stream
            .snapshot()
            .with_provenance(value.provenance().clone()))
    } else {
        crate::pipeline_authorization::admit_direct(executor, request).await?;
        Ok(value)
    }
}

pub(crate) async fn cancel(
    input: Option<CliOutput>,
    executor: &CloudTerrastodonExecutor,
) -> Result<CliOutput> {
    let stream = input
        .as_ref()
        .and_then(handle)
        .ok_or_else(|| eyre!("cancel requires a stream handle"))?;
    let request = executor
        .stage_request()
        .ok_or_else(|| eyre!("Missing stream cancellation request"))?;
    stream
        .admit_access(executor, request, vec![ResourceCapabilityRight::Control])
        .await?;
    stream.history.cancel();
    Ok(CliOutput::facet(stream.history.id().to_string()))
}

pub(crate) fn new_items(input: Option<CliOutput>) -> Result<CliOutput> {
    ensure!(
        input.as_ref().and_then(handle).is_some(),
        "new requires a stream"
    );
    let input = input.ok_or_else(|| eyre!("new requires input"))?;
    let p = handle(&input).map(|s| s.provenance()).unwrap_or_default();
    Ok(input.with_provenance(p))
}

/// Determine the item contract without inspecting user data. A record with
/// an Err field does not imply a failed command.
pub fn stream_is_result(value: &PublishedStream) -> bool {
    let Some(shape) = value.0.shape.as_ref() else {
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

pub(crate) async fn supervise_provider<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    if let Ok(control) = PROVIDER.try_with(Arc::clone) {
        control.supervise(work).await
    } else {
        work.await
    }
}

#[tokio::test]
async fn hidden_batch_survives_later_public_batches() -> Result<()> {
    teamy_cancellation::CancellationToken::new()
        .with_async_scope(async |scope| {
            let (writer, history) =
                StreamHistory::open(teamy_cancellation::CancellationToken::new());
            let stream = ShellStream {
                cursors: Default::default(),
                handle_id: Default::default(),
                owner: cloud_terrastodon_execution::CallerPrincipal::Human,
                revoked: Default::default(),
                provider: Default::default(),
                run_id: None,
                job: Uuid::new_v4(),
                history,
                shape: None,
                command: String::new(),
                started: Instant::now(),
                scalar: OnceLock::new(),
                lineage: Default::default(),
            };
            LIVE.scope((writer, stream.lineage.clone()), async {
                for p in [ValueProvenance::new().mark_hidden(), ValueProvenance::new()] {
                    assert!(emit_events(
                        &CliOutput::facet(vec![1u32]).with_provenance(p),
                        &scope
                    )?);
                    assert!(stream.snapshot().provenance().has_hidden_content());
                }
                eyre::Ok(())
            })
            .await
        })
        .await
}

use cloud_terrastodon_ctmp::CtmpControlMessage;
use cloud_terrastodon_execution::LiveHandle;
use tokio::sync::mpsc::Receiver;
pub(crate) fn provider_commands(
    supported: bool,
) -> (Option<Arc<dyn LiveHandle>>, Receiver<CtmpControlMessage>) {
    let p = PROVIDER.try_with(Arc::clone).unwrap_or_default();
    let handle = p
        .handle
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(Weak::upgrade);
    (handle, p.subscribe(supported))
}
pub(crate) fn provider_state(value: Value, lineage: &ValueProvenance) {
    let _ = PROVIDER.try_with(|p| {
        *p.state.lock().unwrap_or_else(|e| e.into_inner()) = Some((value, lineage.clone()))
    });
}

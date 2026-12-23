use crate::LivePlaybackHandle;
use crate::provider_daemon::Handles;
use crate::provider_daemon_pool::Stamp;
use crate::provider_daemon_pool::check_catalogue;
use crate::provider_diagnostics::ProviderDiagnostics;
use cloud_terrastodon_ctmp::CtmpCallRequest;
use cloud_terrastodon_ctmp::CtmpControlMessage as Control;
use cloud_terrastodon_ctmp::CtmpStreamEvent as Event;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::Output;
use cloud_terrastodon_ctmp::PLAYBACK_INTERRUPTION_TYPE_ID;
use cloud_terrastodon_ctmp::PLAYBACK_STATE_TYPE_ID;
use cloud_terrastodon_ctmp::validate_ctmp_payload;
use cloud_terrastodon_ctmp_vox::CtmpClient;
use cloud_terrastodon_ctmp_vox::StreamLink;
use cloud_terrastodon_ctmp_vox::channel;
use cloud_terrastodon_ctmp_vox::initiator_on;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::ValueProvenance;
use cloud_terrastodon_mods::Build;
use cloud_terrastodon_mods::Store;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use jiff::Timestamp;
use std::fs::File;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use tokio::process::Child;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio::time::sleep;
use tokio::time::sleep_until;
use tokio::time::timeout;

pub(super) struct ProviderSession {
    client: Mutex<Option<Arc<CtmpClient>>>,
    child: tokio::sync::Mutex<Child>,
    diagnostics: ProviderDiagnostics,
    files: Mutex<Vec<File>>,
    epoch: u64,
    stamp: Stamp,
    revoked: CancellationToken,
    handles: Mutex<Handles>,
}
impl ProviderSession {
    pub(super) fn authorize(executor: &CloudTerrastodonExecutor, epoch: u64) -> Result<()> {
        ensure!(
            executor.caller().origin() == executor.origin(),
            "inconsistent provider caller"
        );
        ensure!(Store::generation() == epoch, "provider activation changed");
        for permit in executor.active_permits() {
            ensure!(
                !permit.is_expired_at(Timestamp::now())?,
                "expired provider permit"
            );
        }
        ensure!(
            !executor.active_permits().is_empty(),
            "missing provider permit"
        );
        Ok(())
    }

    // An idle call still expires on time, even if the provider sends no events.
    async fn permit_expired(executor: &CloudTerrastodonExecutor) -> Result<()> {
        let mut earliest = None;
        for permit in executor.active_permits() {
            if let Some(expiry) = permit.expires_at()? {
                earliest = Some(expiry.min(earliest.unwrap_or(expiry)));
            }
        }
        let Some(expiry) = earliest else {
            return std::future::pending().await;
        };
        let now = Timestamp::now();
        if now < expiry {
            sleep(expiry.duration_since(now).unsigned_abs()).await;
        }
        eyre::bail!("expired provider permit");
    }

    fn lock_bundle(build: &Build) -> Result<Vec<File>> {
        let exe = build
            .origin
            .executable()
            .ok_or_else(|| eyre!("expected external provider"))?;
        let mut open = File::options();
        open.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            open.share_mode(1); // FILE_SHARE_READ, deny writes and replacement
        }
        let mut files = vec![open.open(exe)?];
        for name in build.manifest.dependencies.keys() {
            files.push(open.open(exe.with_file_name(name))?);
        }
        build.verify("")?;
        Ok(files)
    }

    fn command(build: &Build, mode: &str) -> Result<Command> {
        let exe = build
            .origin
            .executable()
            .ok_or_else(|| eyre!("missing executable"))?;
        let directory = exe
            .parent()
            .ok_or_else(|| eyre!("missing executable parent"))?;
        let mut cmd = Command::new(exe);
        cmd.arg(mode)
            .current_dir(directory)
            .env_clear()
            .env("PATH", directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000).env(
            "SystemRoot",
            std::env::var_os("SystemRoot").ok_or_else(|| eyre!("missing SystemRoot"))?,
        );
        Ok(cmd)
    }

    pub(super) async fn connect(build: Build, epoch: u64, stamp: Stamp) -> Result<Self> {
        let (files, build) = tokio::task::spawn_blocking(move || {
            Self::lock_bundle(&build).map(|files| (files, build))
        })
        .await??;
        let mut command = Self::command(&build, "--ctmp-serve")?;
        for name in [
            // The Windows speech engine resolves its installed voices through WINDIR.
            "WINDIR",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
            "ProgramData",
            "HOME",
            // Local model-backend runtimes resolve GPU toolkits and model caches via these paths.
            "CUDA_PATH",
            "HF_HOME",
            "HF_HUB_CACHE",
            "HUGGINGFACE_HUB_CACHE",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }

        check_catalogue(epoch, stamp).await?;
        let mut child = command.spawn().wrap_err("Starting CTMP provider")?;
        let mut diagnostics = ProviderDiagnostics::capture(
            child
                .stderr
                .take()
                .ok_or_else(|| eyre!("no provider stderr"))?,
        );
        let client = match Self::handshake(&mut child, &build, epoch, stamp).await {
            Ok(client) => client,
            Err(error) => {
                if let Err(error) = child.kill().await {
                    tracing::warn!(%error, "Stopping provider after failed startup");
                }
                diagnostics.finish().await;
                return Err(diagnostics.report(error));
            }
        };
        Ok(Self {
            client: Mutex::new(Some(Arc::new(client))),
            child: child.into(),
            diagnostics,
            files: files.into(),
            epoch,
            stamp,
            revoked: CancellationToken::new(),
            handles: Mutex::default(),
        })
    }

    async fn handshake(
        child: &mut Child,
        build: &Build,
        epoch: u64,
        stamp: Stamp,
    ) -> Result<CtmpClient> {
        let link = StreamLink::new(
            child
                .stdout
                .take()
                .ok_or_else(|| eyre!("no provider stdout"))?,
            child
                .stdin
                .take()
                .ok_or_else(|| eyre!("no provider stdin"))?,
        )
        .max_receive_frame_bytes(9 * 1024 * 1024);
        let client = initiator_on(link)
            .establish::<CtmpClient>()
            .await
            .wrap_err("Vox connection failed")?;

        let described = client
            .describe()
            .await
            .wrap_err("Describing CTMP provider")?;
        // Post-build `ctmp-package` appends runtime DLL digests to the PE resource
        // manifest after `--ctmp-export`. Accept either the packaged manifest
        // verbatim or the exact compiled-in export before dependency digests.
        let mut expected_export = build.manifest.clone();
        expected_export.dependencies.clear();
        ensure!(
            described == build.manifest.encode()? || described == expected_export.encode()?,
            "CTMP registration mismatch"
        );
        check_catalogue(epoch, stamp).await?;
        Ok(client)
    }

    pub(super) fn valid(&self, epoch: u64, stamp: Stamp) -> bool {
        self.epoch == epoch
            && self.stamp == stamp
            && Store::generation() == epoch
            && !self.revoked.is_cancelled()
            && match self.child.try_lock() {
                Ok(mut child) => match child.try_wait() {
                    Ok(status) => status.is_none(),
                    Err(error) => {
                        tracing::warn!(%error, "Checking provider status failed");
                        false
                    }
                },
                Err(_) => true,
            }
    }
    pub(super) async fn revoked(&self) {
        self.revoked.cancelled().await;
    }
    pub(super) async fn exited(&self) {
        let mut child = self.child.lock().await;
        let reason = match child.wait().await {
            Ok(status) => format!("Provider exited ({status})"),
            Err(error) => {
                tracing::warn!(%error, "Provider wait failed");
                format!("Provider wait failed: {error}")
            }
        };
        self.revoked.request_cancel(reason);
    }
    pub(super) async fn shutdown(&self) {
        // Close the client to let the provider finish its stdio loop.
        self.client.lock().unwrap_or_else(|e| e.into_inner()).take();
        if timeout(Duration::from_secs(1), self.exited())
            .await
            .is_err()
        {
            self.revoke().await;
        }
    }
    pub(super) fn has_handles(&self) -> bool {
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        handles.retain(|h| h.upgrade().is_some_and(|h| !h.descriptor().revoked));
        !handles.is_empty()
    }
    pub(super) async fn revoke(&self) {
        self.revoked.request_cancel("provider revoked");
        let handles = std::mem::take(&mut *self.handles.lock().unwrap_or_else(|e| e.into_inner()));
        for handle in handles.into_iter().filter_map(|h| h.upgrade()) {
            handle.revoke();
        }
        if let Err(error) = self.child.lock().await.kill().await {
            tracing::warn!(%error, "Stopping revoked provider failed");
        }
        self.files.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    fn attach(
        &self,
        executor: &CloudTerrastodonExecutor,
        handle: &Arc<dyn LiveHandle>,
    ) -> Result<()> {
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        ensure!(
            !self.revoked.is_cancelled()
                && handle.descriptor().owner == *executor.caller()
                && executor
                    .live_handles()
                    .resolve_live(handle.handle_id())
                    .is_some_and(|h| h.matches(handle)),
            "invalid provider stream owner or lease"
        );
        handles.push(Arc::downgrade(handle));
        Ok(())
    }
    fn playback_handle(
        summary: Option<&str>,
        executor: &CloudTerrastodonExecutor,
        lineage: &ValueProvenance,
        commands: mpsc::Sender<Control>,
        events: mpsc::Receiver<Event>,
    ) -> Option<Arc<LivePlaybackHandle>> {
        (summary == Some(PLAYBACK_INTERRUPTION_TYPE_ID))
            .then(|| LivePlaybackHandle::register(executor, lineage.clone(), commands, events))
    }

    async fn state_update(
        descriptor: &ModDescriptor,
        type_name: String,
        payload_json: String,
        updates: Option<&mpsc::Sender<Event>>,
    ) -> Result<Value> {
        let state = validate_ctmp_payload(descriptor, &type_name, &payload_json)?;
        if type_name == PLAYBACK_STATE_TYPE_ID
            && let Some(updates) = updates
        {
            updates
                .send(Event::StateUpdate {
                    type_name,
                    payload_json,
                })
                .await?;
        }
        Ok(state)
    }

    pub(super) async fn call(
        &self,
        executor: &CloudTerrastodonExecutor,
        d: &ModDescriptor,
        request: CtmpCallRequest,
        lineage: &ValueProvenance,
    ) -> Result<Vec<Result<Value, String>>> {
        self.diagnostics.begin_call(executor.caller(), lineage);
        self.receive(executor, d, request, lineage)
            .await
            .map_err(|error| self.diagnostics.report(error))
    }

    /// Execute one declared CTMP model-backend route (`models` or `chat`),
    /// streaming validated items to `on_item` as they arrive.
    pub(super) async fn call_model_backend(
        &self,
        executor: &CloudTerrastodonExecutor,
        d: &ModDescriptor,
        request: CtmpCallRequest,
        on_item: impl FnMut(Value) -> Result<()>,
    ) -> Result<Vec<Result<Value, String>>> {
        let lineage = ValueProvenance::new();
        self.diagnostics.begin_call(executor.caller(), &lineage);
        self.receive_model_backend(executor, d, request, on_item)
            .await
            .map_err(|error| self.diagnostics.report(error))
    }

    async fn receive_model_backend(
        &self,
        executor: &CloudTerrastodonExecutor,
        d: &ModDescriptor,
        request: CtmpCallRequest,
        mut on_item: impl FnMut(Value) -> Result<()>,
    ) -> Result<Vec<Result<Value, String>>> {
        let routes = d.model_backend_routes().ok_or_else(|| {
            eyre!(
                "mod `{}` does not implement the CTMP model backend contract",
                d.id
            )
        })?;
        ensure!(
            request.command_path == routes.list_command_path
                || request.command_path == routes.chat_command_path,
            "command `{}` is not a declared CTMP model backend route",
            request.command_path.join(" ")
        );
        let node = request.validate(d)?;
        let contract = node
            .contract
            .as_ref()
            .ok_or_else(|| eyre!("missing contract"))?;
        let many = request.streaming;
        ensure!(
            Store::generation() == self.epoch,
            "provider activation changed"
        );
        ensure!(
            facet_json::to_string(&request)?.len() <= 8 * 1024 * 1024,
            "oversized CTMP request"
        );
        let client = self
            .client
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| eyre!("provider stopped"))?;
        let (events, mut rx) = channel::<Event>();
        let (tx, control) = channel::<Control>();
        let invoke = client.invoke(request, events, control);
        tokio::pin!(invoke);
        let mut acknowledged = false;
        let mut ended = false;
        let mut cancelling = false;
        let mut results = Vec::new();
        let mut drain = None;
        while !ended || !acknowledged {
            tokio::select! {
                biased;
                _ = self.revoked.cancelled() => {
                    let reason = self.revoked.cancellation_reason()
                        .unwrap_or_else(|| "Provider revoked".to_owned());
                    return Err(eyre!("{reason}"));
                }
                _ = executor.cancellation().cancelled(), if !cancelling => {
                    cancelling = true;
                    drain = Some(Instant::now() + LivePlaybackHandle::DRAIN);
                    timeout(LivePlaybackHandle::DRAIN, tx.send(Control::Cancel { reason: None }))
                        .await
                        .wrap_err("Provider cancellation timed out")?
                        .wrap_err("Sending provider cancellation")?;
                }
                _ = async {
                    if let Some(end) = drain {
                        sleep_until(end).await;
                    }
                }, if drain.is_some() => {
                    return Err(eyre!("provider cancellation timed out"));
                }
                result = &mut invoke, if !acknowledged => {
                    ensure!(result.wrap_err("Vox call failed")?, "provider delivery failed");
                    acknowledged = true;
                }
                packet = rx.recv(), if !ended => {
                    let frame = packet.wrap_err("Receiving Vox event")?
                        .ok_or_else(|| eyre!("missing terminal event"))?;
                    let mut event = None;
                    frame.map(|v| event = Some(v));
                    ensure!(Store::generation() == self.epoch, "provider activation changed");
                    match event.ok_or_else(|| eyre!("missing event"))? {
                        Event::Item(item) => {
                            ensure!(many || results.is_empty(), "extra scalar");
                            let (Output::Value(id) | Output::Stream(id)) = &contract.output else {
                                eyre::bail!("unexpected item");
                            };
                            let value = match item {
                                Ok(json) => {
                                    let validated = validate_ctmp_payload(d, id, &json)?;
                                    on_item(validated.clone())?;
                                    Ok(validated)
                                }
                                Err(e) => Err(format!("{}: {}", e.code, e.message)),
                            };
                            results.push(value);
                        }
                        Event::StateUpdate { .. } | Event::Progress { .. } => {}
                        Event::Diagnostic(message) => {
                            tracing::info!(provider = %d.id, "{message}");
                        }
                        Event::Failed(reason) => return Err(eyre!("provider failed: {reason}")),
                        terminal @ (Event::Completed { .. } | Event::Cancelled { .. }) => {
                            let cancelled = matches!(terminal, Event::Cancelled { .. });
                            ensure!(!cancelled || cancelling, "unexpected provider cancellation");
                            ended = true;
                        }
                    }
                }
            }
        }
        executor.cancellation().bail_if_cancelled()?;
        Ok(results)
    }

    async fn receive(
        &self,
        executor: &CloudTerrastodonExecutor,
        d: &ModDescriptor,
        request: CtmpCallRequest,
        lineage: &ValueProvenance,
    ) -> Result<Vec<Result<Value, String>>> {
        let node = request.validate(d)?;
        let contract = node
            .contract
            .as_ref()
            .ok_or_else(|| eyre!("missing contract"))?;
        let many = request.streaming;
        let (events, mut rx) = channel::<Event>();
        let (tx, control) = channel::<Control>();
        let (lease, mut commands) = crate::shell_stream::provider_commands(node.supports_pause);
        if let Some(handle) = &lease {
            self.attach(executor, handle)?;
        }
        Self::authorize(executor, self.epoch)?;
        ensure!(
            facet_json::to_string(&request)?.len() <= 8 * 1024 * 1024,
            "oversized CTMP request"
        );
        let client = self
            .client
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| eyre!("provider stopped"))?;
        // Opt in through the manifest's summary contract, independent of provider name.
        let (play_tx, mut play_rx) = mpsc::channel(1);
        let (updates, play_events) = mpsc::channel(8);
        let playback = Self::playback_handle(
            node.summary_type.as_deref(),
            executor,
            lineage,
            play_tx,
            play_events,
        );
        if let Some(lease) = &playback {
            self.attach(executor, &(lease.clone() as Arc<dyn LiveHandle>))?;
        }
        let invoke = client.invoke(request, events, control);
        tokio::pin!(invoke);
        let mut acknowledged = false;
        let mut ended = false;
        let mut cancelling = false;
        let mut results = Vec::new();
        let mut drain = None;
        let expiry = Self::permit_expired(executor);
        tokio::pin!(expiry);
        while !ended || !acknowledged {
            tokio::select! {
                biased;
                _ = self.revoked.cancelled() => {
                    let reason = self.revoked.cancellation_reason()
                        .unwrap_or_else(|| "Provider revoked".to_owned());
                    return Err(eyre!("{reason}"));
                }
                result = &mut expiry => result?,
                _ = executor.cancellation().cancelled(), if !cancelling => {
                    cancelling = true;
                    drain = Some(Instant::now() + LivePlaybackHandle::DRAIN);
                    if let Some(lease) = &playback {
                        lease.revoke();
                    } else {
                        timeout(LivePlaybackHandle::DRAIN, tx.send(Control::Cancel { reason: None }))
                            .await
                            .wrap_err("Provider cancellation timed out")?
                            .wrap_err("Sending provider cancellation")?;
                    }
                }
                _ = async {
                    if let Some(end) = drain {
                        sleep_until(end).await;
                    }
                }, if drain.is_some() => {
                    return Err(eyre!("provider cancellation timed out"));
                }
                Some(cancel) = play_rx.recv(), if playback.is_some() && !ended => {
                    cancelling = true;
                    drain.get_or_insert_with(|| Instant::now() + LivePlaybackHandle::DRAIN);
                    timeout(LivePlaybackHandle::DRAIN, tx.send(cancel))
                        .await
                        .wrap_err("Playback cancellation timed out")?
                        .wrap_err("Sending playback cancellation")?;
                }
                Some(message) = commands.recv(), if !ended && !cancelling => {
                    Self::authorize(executor, self.epoch)?;
                    message.validate_for(d, node)?;
                    tx.send(message).await.wrap_err("Sending provider control")?;
                }
                result = &mut invoke, if !acknowledged => {
                    ensure!(result.wrap_err("Vox call failed")?, "provider delivery failed");
                    acknowledged = true;
                }
                packet = rx.recv(), if !ended => {
                    let frame = packet.wrap_err("Receiving Vox event")?
                        .ok_or_else(|| eyre!("missing terminal event"))?;
                    let mut event = None;
                    frame.map(|v| event = Some(v));
                    Self::authorize(executor, self.epoch)?;
                    match event.ok_or_else(|| eyre!("missing event"))? {
                        Event::Item(item) => {
                            ensure!(many || results.is_empty(), "extra scalar");
                            let (Output::Value(id) | Output::Stream(id)) = &contract.output else {
                                eyre::bail!("unexpected item");
                            };
                            let value = match item {
                                Ok(json) => Ok(validate_ctmp_payload(d, id, &json)?),
                                Err(e) => Err(format!("{}: {}", e.code, e.message)),
                            };
                            crate::shell_stream::observe(lineage);
                            if many {
                                let row = match &value {
                                    Ok(v) => v.clone(),
                                    Err(e) => error_row(e.clone())?,
                                };
                                crate::shell_stream::emit(vec![row])?;
                            }
                            results.push(value);
                        }
                        Event::StateUpdate { type_name, payload_json } => {
                            let state = Self::state_update(
                                d,
                                type_name,
                                payload_json,
                                playback.as_ref().map(|_| &updates),
                            )
                            .await?;
                            crate::shell_stream::observe(lineage);
                            crate::shell_stream::provider_state(state, lineage);
                        }
                        Event::Progress { items, bytes } => {
                            crate::shell_stream::progress(items, bytes);
                        }
                        Event::Diagnostic(message) => {
                            if !lineage.has_hidden_content() {
                                tracing::info!(provider = %d.id, "{message}");
                            }
                        }
                        Event::Failed(reason) => return Err(eyre!("provider failed: {reason}")),
                        terminal @ (Event::Completed { .. } | Event::Cancelled { .. }) => {
                            let cancelled = matches!(terminal, Event::Cancelled { .. });
                            if let Event::Completed { summary_json: Some(json) }
                            | Event::Cancelled { summary_json: Some(json) } = &terminal
                            {
                                let ty = node
                                    .summary_type
                                    .as_deref()
                                    .ok_or_else(|| eyre!("undeclared summary"))?;
                                validate_ctmp_payload(d, ty, json)?;
                            }
                            ensure!(!cancelled || cancelling, "unexpected provider cancellation");
                            if let Some(lease) = &playback {
                                updates.send(terminal).await?;
                                if cancelled {
                                    lease.interrupt(LivePlaybackHandle::DRAIN).await?;
                                }
                            }
                            ended = true;
                        }
                    }
                }
            }
        }
        executor.cancellation().bail_if_cancelled()?;
        Ok(results)
    }
}

pub(super) fn error_row(message: String) -> Result<Value> {
    let row = Result::<(), _>::Err(message);
    Ok(facet_json::from_str(&facet_json::to_string(&row)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlaybackInterruption;
    use crate::PlaybackProgress;
    use crate::PlaybackState;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_ctmp::Command as CtmpCommand;
    use cloud_terrastodon_ctmp::Contract;
    use cloud_terrastodon_ctmp::TypeGraph;
    use cloud_terrastodon_ctmp_vox::CtmpService;
    use cloud_terrastodon_ctmp_vox::CtmpServiceDispatcher;
    use cloud_terrastodon_ctmp_vox::Rx;
    use cloud_terrastodon_ctmp_vox::Tx;
    use cloud_terrastodon_ctmp_vox::acceptor_on;
    use cloud_terrastodon_ctmp_vox::memory_link_pair;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use facet::Facet;

    #[derive(Clone)]
    struct Player(ModDescriptor);

    impl CtmpService for Player {
        async fn describe(&self) -> String {
            facet_json::to_string(&self.0).unwrap()
        }
        async fn invoke(
            &self,
            request: CtmpCallRequest,
            events: Tx<Event>,
            control: Rx<Control>,
        ) -> bool {
            cloud_terrastodon_ctmp_vox::dispatch(
                &self.0,
                request,
                events,
                control,
                async |_, tx, mut commands| {
                    tx.send(Event::StateUpdate {
                        type_name: PLAYBACK_STATE_TYPE_ID.into(),
                        payload_json: facet_json::to_string(&PlaybackState::Playing)?,
                    })
                    .await?;
                    assert!(matches!(
                        commands.recv().await,
                        Some(Control::Cancel { .. })
                    ));
                    Ok(Some(facet_json::to_string(&PlaybackInterruption {
                        progress: PlaybackProgress::Unknown,
                        elapsed: Duration::from_secs(1),
                        spoken_prefix: Some("heard".into()),
                        remaining_text: None,
                        disclosure: Default::default(),
                    })?))
                },
            )
            .await
        }
    }

    #[tokio::test]
    async fn qualified_playback_survives_vox_and_interrupts_after_playing() -> Result<()> {
        let mut graph = TypeGraph::new("speaker");
        graph.bind_playback::<PlaybackInterruption, PlaybackState>()?;
        graph.export(PlaybackState::SHAPE)?;
        let mut command = CtmpCommand::new("play", &[]);
        command.summary_type = Some(graph.export(PlaybackInterruption::SHAPE)?);
        let input = graph.export(bool::SHAPE)?;
        command.contract = Some(Contract {
            input: input.clone(),
            output: Output::Stream(input),
            effects: vec![],
        });
        let player = Player(ModDescriptor {
            id: "speaker".into(),
            commands: vec![command],
            things: graph.finish(),
        });
        let (client, server) = memory_link_pair(16);
        let serve = async move {
            let connection = acceptor_on(server)
                .on_lane(CtmpServiceDispatcher::new(player))
                .establish_connection()
                .await
                .unwrap();
            connection.closed().await;
        };
        let exercise = CancellationToken::new().with_async_scope(async move |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let client = initiator_on(client)
                .establish::<CtmpClient>()
                .await
                .unwrap();
            let descriptor: ModDescriptor =
                facet_json::from_str(&client.describe().await.unwrap())?;
            let request = CtmpCallRequest {
                command_path: vec!["play".into()],
                arguments_json: "true".into(),
                pipeline_input_json: None,
                streaming: true,
            };
            let node = request.validate(&descriptor)?;
            let (commands, mut control) = mpsc::channel(1);
            let (updates, states) = mpsc::channel(2);
            let lease = ProviderSession::playback_handle(
                node.summary_type.as_deref(),
                &executor,
                &ValueProvenance::new(),
                commands,
                states,
            )
            .unwrap();
            let (events, mut rx) = channel();
            let (tx, stop) = channel();
            let receive = async {
                while let Some(frame) = rx.recv().await.unwrap() {
                    let mut event = None;
                    frame.map(|value| event = Some(value));
                    match event.unwrap() {
                        Event::StateUpdate {
                            type_name,
                            payload_json,
                        } => {
                            ProviderSession::state_update(
                                &descriptor,
                                type_name,
                                payload_json,
                                Some(&updates),
                            )
                            .await?;
                            lease.revoke();
                            tx.send(control.recv().await.unwrap()).await.unwrap();
                        }
                        terminal @ Event::Cancelled { .. } => {
                            if let Event::Cancelled {
                                summary_json: Some(json),
                            } = &terminal
                            {
                                validate_ctmp_payload(
                                    &descriptor,
                                    PLAYBACK_INTERRUPTION_TYPE_ID,
                                    json,
                                )?;
                            }
                            updates.send(terminal).await?;
                            let report = lease.interrupt(LivePlaybackHandle::DRAIN).await?;
                            assert_eq!(report.spoken_prefix.as_deref(), Some("heard"));
                            return eyre::Ok(());
                        }
                        other => panic!("unexpected event {other:?}"),
                    }
                }
                Err(eyre!("missing interruption"))
            };
            let (response, received) = tokio::join!(client.invoke(request, events, stop), receive);
            assert!(response.unwrap());
            received
        });
        tokio::time::timeout(LivePlaybackHandle::DRAIN, async {
            tokio::select! {
                result = exercise => result,
                () = serve => Err(eyre!("unexpected disconnect")),
            }
        })
        .await?
    }
}

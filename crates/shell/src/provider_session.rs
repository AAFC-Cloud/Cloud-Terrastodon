use crate::LivePlaybackHandle;
use crate::provider_daemon::Handles;
use crate::provider_daemon_pool::Stamp;
use crate::provider_daemon_pool::current;
use cloud_terrastodon_ctmp::CtmpCallRequest;
use cloud_terrastodon_ctmp::CtmpControlMessage as Control;
use cloud_terrastodon_ctmp::CtmpStreamEvent as Event;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::Output;
use cloud_terrastodon_ctmp::validate_ctmp_payload;
use cloud_terrastodon_ctmp_vox::CtmpClient;
use cloud_terrastodon_ctmp_vox::StreamLink;
use cloud_terrastodon_ctmp_vox::channel;
use cloud_terrastodon_ctmp_vox::initiator_on;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::StreamHistory;
use cloud_terrastodon_execution::ValueProvenance;
use cloud_terrastodon_mods::Build;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use jiff::Timestamp;
use std::collections::VecDeque;
use std::fs::File;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use tokio::process::Child;
use tokio::process::Command;
use tokio::sync::mpsc;

pub(super) struct ProviderSession {
    client: Mutex<Option<Arc<CtmpClient>>>,
    child: tokio::sync::Mutex<Child>,
    files: Mutex<Vec<File>>,
    epoch: u64,
    stamp: Stamp,
    revoked: CancellationToken,
    handles: Mutex<Handles>,
}
impl ProviderSession {
    pub(super) fn authorize(
        executor: &CloudTerrastodonExecutor,
        epoch: u64,
        stamp: Stamp,
    ) -> Result<()> {
        ensure!(
            executor.caller().origin() == executor.origin(),
            "inconsistent provider caller"
        );
        ensure!(current(epoch, stamp), "provider activation changed");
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
            .stderr(Stdio::null())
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
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }

        ensure!(current(epoch, stamp), "revoked before spawn");
        let mut child = command.spawn()?;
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
            .map_err(|e| eyre!("Vox connection failed: {e:?}"))?;

        let described = client
            .describe()
            .await
            .map_err(|e| eyre!("describe: {e:?}"))?;
        ensure!(
            described == build.manifest.encode()?,
            "CTMP registration mismatch"
        );
        Ok(Self {
            client: Mutex::new(Some(Arc::new(client))),
            child: child.into(),
            files: files.into(),
            epoch,
            stamp,
            revoked: CancellationToken::new(),
            handles: Mutex::default(),
        })
    }
    pub(super) fn valid(&self) -> bool {
        current(self.epoch, self.stamp)
            && !self.revoked.is_cancelled()
            && match self.child.try_lock() {
                Ok(mut child) => matches!(child.try_wait(), Ok(None)),
                Err(_) => true,
            }
    }
    pub(super) async fn exited(&self) {
        let mut child = self.child.lock().await;
        if let Err(error) = child.wait().await {
            tracing::warn!(%error,"provider wait failed");
        }
        self.revoked.request_cancel("provider exited");
    }
    pub(super) async fn shutdown(&self) {
        // Close the client to let the provider finish its stdio loop.
        self.client.lock().unwrap_or_else(|e| e.into_inner()).take();
        if tokio::time::timeout(Duration::from_secs(1), self.exited())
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
            tracing::debug!(%error,"provider already exited");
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
                    .is_some_and(|h| Arc::ptr_eq(&h, handle)),
            "invalid provider stream owner or lease"
        );
        handles.push(Arc::downgrade(handle));
        Ok(())
    }
    pub(super) async fn call(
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
        Self::authorize(executor, self.epoch, self.stamp)?;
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
        let playback = if node.summary_type.as_deref() == Some("PlaybackInterruption") {
            let lease =
                LivePlaybackHandle::register(executor, lineage.clone(), play_tx, play_events);
            self.attach(executor, &(lease.clone() as Arc<dyn LiveHandle>))?;
            Some(lease)
        } else {
            None
        };
        let invoke = client.invoke(request, events, control);
        tokio::pin!(invoke);
        let mut acknowledged = false;
        let mut ended = false;
        let mut cancelling = false;
        let mut results = VecDeque::new();
        let mut drain = None;
        let mut deadline = tokio::time::interval(Duration::from_millis(100));
        while !ended || !acknowledged {
            tokio::select! {
                biased;
                _ = self.revoked.cancelled() => return Err(eyre!("provider revoked")),
                _ = deadline.tick() => Self::authorize(executor, self.epoch, self.stamp)?,
                _ = executor.cancellation().cancelled(), if !cancelling => {
                    cancelling = true;
                    drain = Some(tokio::time::Instant::now()+LivePlaybackHandle::DRAIN);
                    if let Some(lease) = &playback{lease.revoke()}else{
                        tokio::time::timeout(LivePlaybackHandle::DRAIN, tx.send(Control::Cancel { reason: None })).await?.map_err(|e| eyre!("{e:?}"))?;
                    }
                }
                _ = async{if let Some(end) = drain{tokio::time::sleep_until(end).await}}, if drain.is_some() => return Err(eyre!("provider cancellation timed out")),
                Some(cancel) = play_rx.recv(), if playback.is_some() && !ended => {
                    cancelling = true;
                    drain.get_or_insert_with(||tokio::time::Instant::now()+LivePlaybackHandle::DRAIN);
                    tokio::time::timeout(LivePlaybackHandle::DRAIN, tx.send(cancel)).await?.map_err(|e|eyre!("{e:?}"))?;
                }
                Some(message) = commands.recv(), if !ended && !cancelling => {
                    Self::authorize(executor, self.epoch, self.stamp)?;
                    message.validate_for(d, node)?;
                    tx.send(message).await.map_err(|e| eyre!("{e:?}"))?;
                }
                result = &mut invoke, if !acknowledged => {
                    ensure!(result.map_err(|e| eyre!("Vox call: {e:?}"))?, "provider delivery failed");
                    acknowledged = true;
                }
                packet = rx.recv(), if !ended => {
                    let frame = packet.map_err(|e| eyre!("Vox receive: {e:?}"))?
                        .ok_or_else(|| eyre!("missing terminal event"))?;
                    let mut event = None;
                    frame.map(|v| event = Some(v));
                    Self::authorize(executor, self.epoch, self.stamp)?;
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
                            if results.len()==StreamHistory::<Value>::DEFAULT_MAX_RETAINED_ITEMS{results.pop_front();}
                            results.push_back(value);
                        }
                        Event::StateUpdate { type_name, payload_json } => {
                            let state = validate_ctmp_payload(d, &type_name, &payload_json)?;
                            crate::shell_stream::observe(lineage);
                            if playback.is_some() && type_name=="PlaybackState"{
                                updates.send(Event::StateUpdate{type_name, payload_json}).await?;
                            }
                            crate::shell_stream::provider_state(state, lineage);
                        }
                        Event::Progress { items, bytes } => crate::shell_stream::progress(items, bytes),
                        Event::Diagnostic(message) => {
                            if !lineage.has_hidden_content() {
                                tracing::info!(provider = %d.id, "{message}");
                            }
                        }
                        Event::Failed(reason) => return Err(eyre!("provider failed: {reason}")),
                        terminal @ (Event::Completed { .. } | Event::Cancelled { .. }) => {
                            let cancelled = matches!(terminal, Event::Cancelled { .. });
                            if let Event::Completed { summary_json: Some(json) }
                            | Event::Cancelled { summary_json: Some(json) } = &terminal {
                                let ty = node.summary_type.as_deref()
                                    .ok_or_else(|| eyre!("undeclared summary"))?;
                                validate_ctmp_payload(d, ty, json)?;
                            }
                            ensure!(!cancelled || cancelling,"unexpected provider cancellation");
                            if let Some(lease) = &playback{
                                updates.send(terminal).await?;
                                if cancelled{lease.interrupt(LivePlaybackHandle::DRAIN).await?;}
                            }
                            ended = true;
                        }
                    }
                }
            }
        }
        executor.cancellation().bail_if_cancelled()?;
        Ok(results.into())
    }
}

pub(super) fn error_row(message: String) -> Result<Value> {
    let row = Result::<(), _>::Err(message);
    Ok(facet_json::from_str(&facet_json::to_string(&row)?)?)
}

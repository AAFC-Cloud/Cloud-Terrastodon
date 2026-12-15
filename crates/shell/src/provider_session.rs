use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp_vox::ProviderClient;
use cloud_terrastodon_ctmp_vox::Status;
use cloud_terrastodon_ctmp_vox::StreamLink;
use cloud_terrastodon_ctmp_vox::initiator_on;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_mods::Build;
use cloud_terrastodon_mods::Snapshot;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::fs::File;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Child;
use tokio::process::Command;
use tokio::sync::Mutex;

/// One bounded warm connection. Taking the session out of the slot before any
/// await means every error, timeout or cancelled future drops and kills it.
pub(crate) struct ProviderSession {
    key: String,
    principal: ExecutionOrigin,
    client: ProviderClient,
    child: Child,
    _files: Vec<File>,
    used: tokio::time::Instant,
}

type Admission<'a> = (
    &'a Snapshot,
    (u64, std::time::SystemTime, Option<std::time::SystemTime>),
);
static WARM: Mutex<Option<ProviderSession>> = Mutex::const_new(None);

impl ProviderSession {
    fn authorize(
        admission: Admission<'_>,
        executor: &CloudTerrastodonExecutor,
        key: &str,
    ) -> Result<()> {
        executor.cancellation().bail_if_cancelled()?;
        let (snapshot, stamp) = admission;
        let store = crate::mod_store()?;
        if store.catalogue_stamp()? == stamp {
            snapshot.require_active(key)?;
        } else {
            // A concurrent revocation still takes effect before disclosing arguments.
            store.snapshot()?.require_active(key)?;
        }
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

    pub(crate) async fn call(
        admission: Admission<'_>,
        executor: &CloudTerrastodonExecutor,
        key: &str,
        build: Build,
        call: cloud_terrastodon_ctmp::StdioCall,
        many: bool,
    ) -> Result<Vec<Result<String, String>>> {
        use cloud_terrastodon_ctmp_vox::AudioClient;
        use cloud_terrastodon_ctmp_vox::AudioEvent;
        use cloud_terrastodon_ctmp_vox::channel;
        use tokio::io::AsyncBufReadExt;
        use tokio::io::BufReader;
        ensure!(
            build.manifest.protocol == cloud_terrastodon_ctmp::PROTOCOL,
            "unsupported CTMP version"
        );
        let (_files, build) =
            tokio::task::spawn_blocking(move || Self::lock_bundle(&build).map(|f| (f, build)))
                .await??;
        let mut command = Self::command(&build, "--ctmp-call")?;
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
        Self::authorize(admission, executor, key)?;
        let mut child = command.stderr(Stdio::piped()).spawn()?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| eyre!("missing provider diagnostics"))?;
        let link = StreamLink::new(
            child
                .stdout
                .take()
                .ok_or_else(|| eyre!("missing CTMP stdout"))?,
            child
                .stdin
                .take()
                .ok_or_else(|| eyre!("missing CTMP stdin"))?,
        )
        .max_receive_frame_bytes(9 * 1024 * 1024);
        let client = initiator_on(link)
            .establish::<AudioClient>()
            .await
            .map_err(|e| eyre!("Vox connect: {e:?}"))?;
        let described = client
            .describe()
            .await
            .map_err(|e| eyre!("Vox describe: {e:?}"))?;
        ensure!(
            Manifest::decode(described.as_bytes())? == build.manifest,
            "CTMP registration mismatch"
        );
        Self::authorize(admission, executor, key)?;
        let (events, mut receiver) = channel::<AudioEvent>();
        let (cancel, cancel_rx) = channel::<bool>();
        let request = facet_json::to_string(&call)?;
        ensure!(request.len() <= 8 * 1024 * 1024, "oversized CTMP request");
        let invoke = async {
            ensure!(
                client
                    .invoke(request, events, cancel_rx)
                    .await
                    .map_err(|e| eyre!("Vox invoke: {e:?}"))?,
                "provider failed to deliver results"
            );
            eyre::Ok(())
        };
        let drain = move |executor: CloudTerrastodonExecutor| async move {
            let mut cancelling = false;
            let mut lines = BufReader::new(stderr).lines();
            let mut logging = true;
            let mut results = Vec::new();
            loop {
                tokio::select! {
                    _=executor.cancellation().cancelled(),if !cancelling=>{
                        cancelling=true;
                        cancel.send(true).await.map_err(|e|eyre!("Vox cancellation: {e:?}"))?;
                    }
                    line=lines.next_line(),if logging=>match line?{
                        Some(message)=>tracing::info!(provider=%build.manifest.provider,"{message}"),
                        None=>logging=false,
                    },
                    frame=receiver.recv()=>{
                        let frame=frame.map_err(|e|eyre!("Vox receive: {e:?}"))?.ok_or_else(||eyre!("provider disconnected before terminal event"))?;
                        let mut event=None;
                        frame.map(|owned|event=Some(owned));
                        match event.ok_or_else(||eyre!("missing audio event"))?{
                            AudioEvent::Batch(batch)=>{
                                ensure!(many||results.len()+batch.len()<=1,"extra scalar result");
                                if many{
                                    let rows=batch.iter().map(|v|crate::result_projection::ResultProjection::materialize(facet_reflect::Peek::new(v))).collect::<Result<Vec<_>,_>>()?;
                                    crate::shell_stream::emit(rows)?;
                                }
                                results.extend(batch);
                            }
                            AudioEvent::Diagnostic(message)=>tracing::info!(provider=%build.manifest.provider,"{message}"),
                            AudioEvent::Progress{items,bytes}=>crate::shell_stream::progress(items,bytes),
                            AudioEvent::Completed=>break,
                            AudioEvent::Cancelled if executor.cancellation().is_cancelled()=>break,
                            AudioEvent::Cancelled=>return Err(eyre!("unexpected provider cancellation")),
                            AudioEvent::Failed(reason)=>return Err(eyre!("provider failed: {reason}")),
                        }
                    }
                }
            }
            eyre::Ok(results)
        };
        let (_, results) = executor.join2(|_| invoke, drain).await?;
        if !executor.cancellation().is_cancelled() {
            Self::authorize(admission, executor, key)?;
        }
        Ok(results)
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

    async fn connect(
        admission: Admission<'_>,
        executor: &CloudTerrastodonExecutor,
        key: &str,
        build: &Build,
        files: Vec<File>,
    ) -> Result<Self> {
        let mut cmd = Self::command(build, "--ctmp-serve")?;
        Self::authorize(admission, executor, key)?;
        let mut child = cmd.spawn()?;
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
            .establish::<ProviderClient>()
            .await
            .map_err(|e| eyre!("Vox connection failed: {e:?}"))?;
        Ok(Self {
            key: key.into(),
            principal: executor.origin(),
            client,
            child,
            _files: files,
            used: tokio::time::Instant::now(),
        })
    }

    pub(crate) async fn status(
        admission: Admission<'_>,
        executor: &CloudTerrastodonExecutor,
        key: &str,
        build: Build,
        command: String,
        arguments: String,
    ) -> Result<Status> {
        let mut slot = WARM.lock().await;
        let (files, build) =
            tokio::task::spawn_blocking(move || Self::lock_bundle(&build).map(|f| (f, build)))
                .await??;
        Self::authorize(admission, executor, key)?;
        let mut session = match slot.take() {
            Some(mut old) if old.key == key && old.principal == executor.origin() => {
                ensure!(old.child.try_wait()?.is_none(), "provider exited");
                old
            }
            _ => Self::connect(admission, executor, key, &build, files).await?,
        };
        // Describe includes no caller-controlled values. Require exact protocol,
        // linked registry and provider identity before disclosing any arguments.
        let registration = session
            .client
            .describe()
            .await
            .map_err(|e| eyre!("Vox describe failed: {e:?}"))?;
        ensure!(
            Manifest::decode(registration.as_bytes())? == build.manifest,
            "Vox registration mismatch"
        );
        Self::authorize(admission, executor, key)?;
        let result = session
            .client
            .status(command, arguments)
            .await
            .map_err(|e| eyre!("Vox status failed: {e:?}"))?;
        Self::authorize(admission, executor, key)?;
        session.used = tokio::time::Instant::now();
        let used = session.used;
        *slot = Some(session);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let mut slot = WARM.lock().await;
            if slot.as_ref().is_some_and(|s| s.used == used) {
                slot.take();
            }
        });
        Ok(result)
    }
}

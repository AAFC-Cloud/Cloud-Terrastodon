use crate::mod_store;
use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp_vox::{ProviderClient, Status, StreamLink, initiator_on};
use cloud_terrastodon_execution::{CloudTerrastodonExecutor, ExecutionOrigin};
use cloud_terrastodon_mods::Build;
use eyre::{Result, ensure, eyre};
use jiff::Timestamp;
use std::fs::File;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::{Child, Command};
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

static WARM: Mutex<Option<ProviderSession>> = Mutex::const_new(None);

impl ProviderSession {
    fn authorize(executor: &CloudTerrastodonExecutor, key: &str) -> Result<()> {
        executor.cancellation().bail_if_cancelled()?;
        mod_store()?.snapshot()?.require_active(key)?;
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

    async fn connect(
        executor: &CloudTerrastodonExecutor,
        key: &str,
        build: &Build,
        files: Vec<File>,
    ) -> Result<Self> {
        let exe = build
            .origin
            .executable()
            .ok_or_else(|| eyre!("missing executable"))?;
        let directory = exe
            .parent()
            .ok_or_else(|| eyre!("missing executable parent"))?;
        let mut cmd = Command::new(exe);
        cmd.arg("--ctmp-serve")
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
        Self::authorize(executor, key)?;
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
        Self::authorize(executor, key)?;
        let mut session = match slot.take() {
            Some(mut old) if old.key == key && old.principal == executor.origin() => {
                ensure!(old.child.try_wait()?.is_none(), "provider exited");
                old
            }
            _ => Self::connect(executor, key, &build, files).await?,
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
        Self::authorize(executor, key)?;
        let result = session
            .client
            .status(command, arguments)
            .await
            .map_err(|e| eyre!("Vox status failed: {e:?}"))?;
        Self::authorize(executor, key)?;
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

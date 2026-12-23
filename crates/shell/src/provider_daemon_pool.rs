use crate::provider_daemon::ProviderDaemon as State;
use crate::provider_session::ProviderSession;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_mods::Build;
use cloud_terrastodon_mods::Store;
use eyre::Report;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::SystemTime;
use tokio::sync::Mutex;
use tokio::sync::watch;
use tokio::time::Instant;
use tokio::time::sleep;
use tokio::time::sleep_until;

pub(super) type Stamp = (u64, SystemTime, Option<SystemTime>);
type Slot = Arc<Mutex<State>>;
#[derive(Default)]
pub(super) struct ProviderDaemonPool {
    slots: Mutex<BTreeMap<(String, u64), Slot>>,
    generation: AtomicU64,
}
pub(super) static POOL: LazyLock<ProviderDaemonPool> = LazyLock::new(ProviderDaemonPool::default);
const IDLE: Duration = Duration::from_secs(30);
/// Model-backend mods keep warm credentials (e.g., broker sessions) or local
/// model weights in memory, so hold their resident daemon longer while still
/// revoking immediately on catalogue or activation changes.
const MODEL_BACKEND_IDLE: Duration = Duration::from_secs(15 * 60);

fn idle_timeout(build: &Build) -> Duration {
    if build
        .manifest
        .mods
        .iter()
        .any(|descriptor| descriptor.model_backend_routes().is_some())
    {
        MODEL_BACKEND_IDLE
    } else {
        IDLE
    }
}

pub(super) async fn check_catalogue(epoch: u64, stamp: Stamp) -> Result<()> {
    let current = tokio::task::spawn_blocking(|| crate::mod_store()?.catalogue_stamp())
        .await?
        .wrap_err("Checking provider catalogue")?;
    ensure!(
        current == stamp && Store::generation() == epoch,
        "provider activation changed"
    );
    Ok(())
}

// Local commits notify immediately. External replacements have no generation
// notification, so share one background check across the daemon's active calls.
async fn invalidation(changes: &mut watch::Receiver<u64>, epoch: u64, stamp: Stamp) -> Report {
    loop {
        tokio::select! {
            change = changes.changed() => return match change {
                Ok(()) => eyre!("provider catalogue changed"),
                Err(error) => Report::new(error).wrap_err("Provider catalogue monitor closed"),
            },
            _ = sleep(Duration::from_secs(5)) => {
                if let Err(error) = check_catalogue(epoch, stamp).await {
                    return error;
                }
            }
        }
    }
}
impl ProviderDaemonPool {
    async fn slot(&self, key: &str) -> (u64, Slot) {
        let mut slots = self.slots.lock().await;
        if let Some(((_, generation), slot)) = slots.iter().find(|((k, _), _)| k == key) {
            return (*generation, slot.clone());
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed);
        let slot = Arc::new(Mutex::new(State::Stopped));
        slots.insert((key.into(), generation), slot.clone());
        (generation, slot)
    }
    pub(super) async fn acquire(
        &'static self,
        key: &str,
        epoch: u64,
        stamp: Stamp,
        build: Build,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Arc<ProviderSession>> {
        self.acquire_inner(key, epoch, stamp, build, executor, true)
            .await
    }

    /// Acquire a warm daemon for a host-level CTMP model-backend call (model
    /// discovery or inference for an active, permitted model-backend mod).
    pub(super) async fn acquire_model_backend(
        &'static self,
        key: &str,
        epoch: u64,
        stamp: Stamp,
        build: Build,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Arc<ProviderSession>> {
        ensure!(
            build
                .manifest
                .mods
                .iter()
                .any(|descriptor| descriptor.model_backend_routes().is_some()),
            "mod `{key}` does not implement the CTMP model backend contract"
        );
        self.acquire_inner(key, epoch, stamp, build, executor, false)
            .await
    }

    async fn acquire_inner(
        &'static self,
        key: &str,
        epoch: u64,
        stamp: Stamp,
        build: Build,
        executor: &CloudTerrastodonExecutor,
        require_shell_permit: bool,
    ) -> Result<Arc<ProviderSession>> {
        let idle = idle_timeout(&build);
        let mut changes = Store::subscribe_generation();
        let (generation, slot, mut state) = loop {
            if require_shell_permit {
                ProviderSession::authorize(executor, epoch)?;
            } else {
                ensure!(Store::generation() == epoch, "provider activation changed");
            }
            let (generation, slot) = self.slot(key).await;
            let mut state = slot.clone().lock_owned().await;
            // A queued caller can outlive the activation it reviewed.
            // Check before reusing or retiring the session in this slot.
            check_catalogue(epoch, stamp).await?;
            if require_shell_permit {
                ProviderSession::authorize(executor, epoch)?;
            } else {
                ensure!(Store::generation() == epoch, "provider activation changed");
            }
            match &*state {
                State::Ready(session, _) if session.valid(epoch, stamp) => {
                    let session = session.clone();
                    *state = State::Ready(session.clone(), Instant::now());
                    return Ok(session);
                }
                State::Ready(..) | State::Draining(_) => {
                    // Keep shutdown alive even if the waiting caller times out.
                    let key = key.to_owned();
                    tokio::spawn(async move {
                        self.stop(&mut state, &key, generation).await;
                    })
                    .await?;
                }
                State::Revoked => continue,
                State::Stopped | State::Starting => break (generation, slot, state),
            }
        };
        *state = State::Starting;
        let started = tokio::select! {
            biased;
            error = invalidation(&mut changes, epoch, stamp) => {
                Err(error.wrap_err("Provider revoked during start"))
            }
            _ = executor.cancellation().cancelled() => Err(eyre!("CTMP start cancelled")),
            result = ProviderSession::connect(build, epoch, stamp) => result,
        };
        let session = match started {
            Ok(s) => Arc::new(s),
            Err(error) => {
                self.stop(&mut state, key, generation).await;
                return Err(error);
            }
        };
        let started = Instant::now();
        *state = State::Ready(session.clone(), started);
        let key = key.to_owned();
        let monitor = slot;
        let process = Arc::downgrade(&session);
        tokio::spawn(async move {
            let mut deadline = started + idle;
            while let Some(running) = process.upgrade() {
                let idle_check = tokio::select! {
                    error = invalidation(&mut changes, epoch, stamp) => {
                        tracing::warn!(%key, error = %format!("{error:#}"), "Provider invalidated");
                        false
                    }
                    _ = running.exited() => false,
                    _ = running.revoked() => false,
                    _ = sleep_until(deadline) => true,
                };
                drop(running);
                let mut state = monitor.lock().await;
                if idle_check
                    && let State::Ready(s, last) = &mut *state
                    && s.valid(epoch, stamp)
                {
                    if Arc::strong_count(s) > 1 || s.has_handles() {
                        *last = Instant::now();
                    }
                    deadline = *last + idle;
                    if deadline > Instant::now() {
                        continue;
                    }
                    *state = State::Draining(s.clone());
                }
                self.stop(&mut state, &key, generation).await;
                break;
            }
        });
        Ok(session)
    }
    async fn stop(&self, state: &mut State, key: &str, generation: u64) {
        let old = std::mem::replace(state, State::Revoked);
        match old {
            State::Draining(session) => session.shutdown().await,
            State::Ready(session, _) => session.revoke().await,
            _ => {}
        }
        self.slots.lock().await.remove(&(key.into(), generation));
    }
}

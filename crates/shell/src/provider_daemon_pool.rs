use crate::provider_daemon::ProviderDaemon as State;
use crate::provider_session::ProviderSession;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_mods::{Build, Store};
use eyre::{Result, eyre};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime};
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep};

pub(super) type Stamp = (u64, SystemTime, Option<SystemTime>);
type Slot = Arc<Mutex<State>>;
#[derive(Default)]
pub(super) struct ProviderDaemonPool {
    slots: Mutex<BTreeMap<(String, u64), Slot>>,
    generation: AtomicU64,
}
pub(super) static POOL: LazyLock<ProviderDaemonPool> = LazyLock::new(ProviderDaemonPool::default);
const TICK: Duration = Duration::from_millis(50);
pub(super) fn current(epoch: u64, stamp: Stamp) -> bool {
    Store::generation() == epoch
        && crate::mod_store()
            .and_then(Store::catalogue_stamp)
            .is_ok_and(|now| now == stamp)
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
        let (generation, slot, mut state) = loop {
            ProviderSession::authorize(executor, epoch, stamp)?;
            let (generation, slot) = self.slot(key).await;
            let mut state = slot.clone().lock_owned().await;
            match &*state {
                State::Ready(session, _) | State::Draining(session) if session.valid() => {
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
        let mut changes = Store::subscribe_generation();
        ProviderSession::authorize(executor, epoch, stamp)?;
        let start = ProviderSession::connect(build, epoch, stamp);
        tokio::pin!(start);
        let started = loop {
            tokio::select! {
                biased;
                _ = changes.changed() => break Err(eyre!("provider revoked during start")),
                _ = executor.cancellation().cancelled() => break Err(eyre!("CTMP start cancelled")),
                result = &mut start => break result,
                _ = sleep(TICK) => if !current(epoch,stamp) {
                    break Err(eyre!("provider revoked during start"));
                }
            }
        };
        let session = match started {
            Ok(s) if current(epoch, stamp) => Arc::new(s),
            Ok(s) => {
                s.revoke().await;
                self.stop(&mut state, key, generation).await;
                return Err(eyre!("provider revoked during start"));
            }
            Err(error) => {
                self.stop(&mut state, key, generation).await;
                return Err(error);
            }
        };
        *state = State::Ready(session.clone(), Instant::now());
        let key = key.to_owned();
        let monitor = slot;
        let process = Arc::downgrade(&session);
        tokio::spawn(async move {
            while let Some(running) = process.upgrade() {
                tokio::select! {
                    _ = changes.changed() => {},
                    _ = running.exited() => {},
                    _ = sleep(TICK) => {},
                }
                drop(running);
                let mut state = monitor.lock().await;
                match &mut *state {
                    State::Ready(s, last) if s.valid() => {
                        if Arc::strong_count(s) > 1 || s.has_handles() {
                            *last = Instant::now();
                        } else if last.elapsed() >= Duration::from_secs(30) {
                            *state = State::Draining(s.clone());
                        }
                        continue;
                    }
                    State::Draining(_) | State::Ready(..) => {
                        self.stop(&mut state, &key, generation).await
                    }
                    _ => {}
                }
                break;
            }
        });
        Ok(session)
    }
    async fn stop(&self, state: &mut State, key: &str, generation: u64) {
        let old = std::mem::replace(state, State::Revoked);
        match old {
            State::Draining(session) if session.valid() => session.shutdown().await,
            State::Ready(session, _) | State::Draining(session) => session.revoke().await,
            _ => {}
        }
        self.slots.lock().await.remove(&(key.into(), generation));
    }
}

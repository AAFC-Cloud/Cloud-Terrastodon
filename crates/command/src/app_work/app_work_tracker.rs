use super::ActiveAppWork;
use super::AppWorkId;
use super::TrackedAppWork;
use super::WorkHandle;
use eyre::Result;
use eyre::eyre;
use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;
use tokio::runtime::Handle;
use tracing::Instrument;
use tracing::info;
use tracing::info_span;

/// Owns admitted background tasks until their outcomes have been observed.
///
/// Shutdown closes admission for every clone, requests each task's linked
/// cancellation signal, and drains all tasks, including after a task panics.
/// Call `finish` while the supplied parent execution scope is still alive.
#[derive(Clone, Debug)]
pub struct AppWorkTracker {
    // The lock makes admission and closing atomic. None means shutdown owns
    // the tasks; clones cannot enqueue more work behind the drain.
    // Poison errors own a borrowed, non-Send guard, so failure paths report the
    // poisoned admission lock without retaining that guard in an eyre report.
    work: Arc<Mutex<Option<TrackedAppWork>>>,
}

impl Default for AppWorkTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl AppWorkTracker {
    /// Tracing span name wrapping every task admitted to [`Self`].
    pub const SPAN_NAME: &str = "background_work";

    /// Tracing span field carrying the job's [`AppWorkId`].
    pub const WORK_ID_FIELD: &str = "work_id";

    pub fn new() -> Self {
        Self {
            work: Arc::new(Mutex::new(Some(TrackedAppWork::default()))),
        }
    }

    /// Admit a task on the supplied runtime and retain it until its outcome is observed.
    ///
    /// The factory receives an automatically cancellable child of `cancellation`.
    /// Deferrals within that child protect required completion during shutdown.
    /// Shutdown closes scheduling admission. Cancellation is checked against the
    /// supplied scope before scheduling and again by the child on its first
    /// poll; a cancelled child never invokes the factory. Existing deferrals
    /// retain their normal scope semantics. Keep the parent scope alive until
    /// [`Self::finish`] has drained every admitted task.
    #[track_caller]
    pub fn spawn<C, F>(
        &self,
        cancellation: &CancellationScope,
        runtime: &Handle,
        description: String,
        factory: C,
    ) -> Result<()>
    where
        C: FnOnce(CancellationScope) -> F + Send + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.spawn_cancellable(cancellation, runtime, description, factory)
            .map(drop)
    }

    /// Admit tracked work and return the token for cancelling this task individually.
    #[track_caller]
    pub fn spawn_cancellable<C, F>(
        &self,
        cancellation: &CancellationScope,
        runtime: &Handle,
        description: String,
        factory: C,
    ) -> Result<CancellationToken>
    where
        C: FnOnce(CancellationScope) -> F + Send + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.spawn_with_mode(cancellation, runtime, description, factory, false)
    }

    /// Admit tracked cooperative work and return the token for cancelling this task individually.
    ///
    /// Unlike [`Self::spawn_cancellable`], once the task is admitted it stays pollable after
    /// cancellation so it can send downstream cancellation controls, drain cleanup, and deliver
    /// its final cancelled outcome.
    #[track_caller]
    pub fn spawn_cooperative<C, F>(
        &self,
        cancellation: &CancellationScope,
        runtime: &Handle,
        description: String,
        factory: C,
    ) -> Result<CancellationToken>
    where
        C: FnOnce(CancellationScope) -> F + Send + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.spawn_with_mode(cancellation, runtime, description, factory, true)
    }

    #[track_caller]
    fn spawn_with_mode<C, F>(
        &self,
        cancellation: &CancellationScope,
        runtime: &Handle,
        description: String,
        factory: C,
        cooperative: bool,
    ) -> Result<CancellationToken>
    where
        C: FnOnce(CancellationScope) -> F + Send + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let mut work = self
            .work
            .lock()
            .map_err(|_| eyre!("Background work lock was poisoned by a panic while it was held"))?;
        let work = work
            .as_mut()
            .ok_or_else(|| eyre!("Cannot enqueue background work after shutdown has begun"))?;
        // Scheduling owns admission; the factory itself receives the child
        // scope and needs no redundant entry cancellation check.
        cancellation.bail_if_cancelled()?;
        let work_id = AppWorkId::new();
        let started_at = Instant::now();
        let span = info_span!(
            AppWorkTracker::SPAN_NAME,
            work_id = %work_id,
            description = %description,
        );
        let (cancellation, future) = if cooperative {
            cancellation.with_async_child_scope(factory)
        } else {
            cancellation.cancellable_child_scope(factory)
        };
        let task = work.tasks.spawn_on(future.instrument(span), runtime);
        work.handles.insert(
            task.id(),
            WorkHandle {
                work_id,
                description,
                started_at,
                cancellation: cancellation.clone(),
            },
        );
        Ok(cancellation)
    }

    /// Request cooperative cancellation for one admitted background job.
    ///
    /// Returns `Ok(true)` if the job is still tracked, or `Ok(false)` if it has
    /// already finished or shutdown has started.
    pub fn cancel(&self, work_id: AppWorkId, reason: impl Into<String>) -> Result<bool> {
        let token = {
            let work = self.work.lock().map_err(|_| {
                eyre!("Background work lock was poisoned by a panic while it was held")
            })?;
            work.as_ref().and_then(|work| {
                work.handles
                    .values()
                    .find(|handle| handle.work_id == work_id)
                    .map(|handle| handle.cancellation.clone())
            })
        };
        let Some(token) = token else {
            return Ok(false);
        };
        token.request_cancel(reason);
        Ok(true)
    }

    pub fn len(&self) -> Result<usize> {
        let work = self
            .work
            .lock()
            .map_err(|_| eyre!("Background work lock was poisoned by a panic while it was held"))?;
        Ok(work.as_ref().map_or(0, |work| work.tasks.len()))
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Snapshot admitted work that the UI has yet to observe completing.
    pub fn active_work(&self) -> Result<Vec<ActiveAppWork>> {
        let mut active: Vec<_> = {
            let work = self.work.lock().map_err(|_| {
                eyre!("Background work lock was poisoned by a panic while it was held")
            })?;
            work.as_ref()
                .into_iter()
                .flat_map(|work| work.handles.iter())
                .map(|(&id, handle)| ActiveAppWork {
                    id,
                    work_id: handle.work_id,
                    description: handle.description.clone(),
                    started_at: handle.started_at,
                    cancel_requested: handle.cancellation.is_cancelled(),
                })
                .collect()
        };
        active.sort_by_key(|job| job.started_at);
        Ok(active)
    }

    /// Reap completed tasks without losing errors or panics before shutdown.
    pub fn prune(&self) -> Result<()> {
        let mut work = self
            .work
            .lock()
            .map_err(|_| eyre!("Background work lock was poisoned by a panic while it was held"))?;
        if let Some(work) = work.as_mut() {
            while let Some(result) = work.tasks.try_join_next_with_id() {
                work.record_completion(result);
            }
        }
        Ok(())
    }

    /// Cancel pending work and await every admitted task before reporting errors.
    ///
    /// A task's own deferrals protect required completion. The drain is itself
    /// required cleanup so an automatic ancestor cannot drop it mid-shutdown.
    pub async fn finish(self, cancellation: &CancellationScope) -> Result<()> {
        cancellation
            .finish_required("drain admitted background work", async move |_cleanup| {
                let work = self
                    .work
                    .lock()
                    .map_err(|_| {
                        eyre!("Background work lock was poisoned by a panic while it was held")
                    })?
                    .take();
                let Some(mut work) = work else {
                    return Ok(());
                };

                for handle in work.handles.values() {
                    handle
                        .cancellation
                        .request_cancel("background work shutdown");
                }
                info!(remaining = work.tasks.len(), "Draining background work");
                while let Some(result) = work.tasks.join_next_with_id().await {
                    work.record_completion(result);
                }
                match work.first_error {
                    Some(error) => Err(error),
                    None => Ok(()),
                }
            })
            .await
    }
}

#[cfg(test)]
mod cooperative_tests {
    use super::AppWorkTracker;
    use std::time::Duration;
    use teamy_cancellation::CancellationToken;
    use tokio::runtime::Handle;
    use tokio::sync::oneshot;
    use tokio::time::timeout;

    #[tokio::test]
    async fn spawn_cooperative_runs_shutdown_cleanup_and_delivers_result_on_cancel()
    -> eyre::Result<()> {
        timeout(Duration::from_secs(5), async {
            CancellationToken::new()
                .with_async_scope(async |scope| {
                    let tracker = AppWorkTracker::new();
                    let (started, ready) = oneshot::channel();
                    let (result_tx, result_rx) = oneshot::channel();
                    let token = tracker.spawn_cooperative(
                        &scope,
                        &Handle::current(),
                        "cooperative cell".to_owned(),
                        async move |child| {
                            let _ = started.send(());
                            child.cancelled().await;
                            // Yield across a poll boundary after cancellation to prove
                            // the task is not auto-dropped before cleanup completes.
                            tokio::task::yield_now().await;
                            let outcome = child.bail_if_cancelled();
                            let _ = result_tx.send(outcome.err().map(|e| e.reason));
                            eyre::Ok(())
                        },
                    )?;
                    ready.await?;
                    token.request_cancel("user stopped cell");
                    let reason = result_rx.await?;
                    assert_eq!(reason.as_deref(), Some("user stopped cell"));
                    tracker.finish(&scope).await
                })
                .await
        })
        .await?
    }
}

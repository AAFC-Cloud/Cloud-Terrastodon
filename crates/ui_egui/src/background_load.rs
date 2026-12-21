use crate::load_state::LoadState;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use eframe::egui::Ui;
use eframe::egui::{self};
use eyre::Result;
use std::panic::AssertUnwindSafe;
use std::panic::catch_unwind;
use std::sync::Arc;
use std::sync::Weak;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use tokio::runtime::Handle;

pub(crate) fn spawn_read(
    tracker: &AppWorkTracker,
    scope: &CancellationScope,
    description: &'static str,
    read: impl FnOnce() + Send + 'static,
) -> Result<()> {
    tracker.spawn(
        scope,
        &Handle::current(),
        description.into(),
        async move |child| {
            // A blocking read cannot be interrupted once dispatched. Keep it
            // visible until its result has been delivered, including on shutdown.
            child
                .deferred(description, async move |_| {
                    let span = tracing::Span::current();
                    tokio::task::spawn_blocking(move || span.in_scope(read)).await?;
                    eyre::Ok(())
                })
                .await
        },
    )
}

// Disk inspection can involve large runtime bundles. Wake the UI once the
// result is ready and let dropping the receiver discard an obsolete read.
pub(crate) fn launch<T: Send + 'static>(
    ui: &Ui,
    task: impl FnOnce() -> Result<T> + Send + 'static,
) -> mpsc::Receiver<Result<T>> {
    launch_context(ui.ctx(), task)
}
pub(crate) fn launch_context<T: Send + 'static>(
    ctx: &egui::Context,
    task: impl FnOnce() -> Result<T> + Send + 'static,
) -> mpsc::Receiver<Result<T>> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    tokio::task::spawn_blocking(move || {
        // An unwinding worker must also wake an idle window. The task is
        // consumed here and is never resumed after a panic.
        let result = catch_unwind(AssertUnwindSafe(task))
            .unwrap_or_else(|_| Err(eyre::eyre!("Background operation panicked")));
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    rx
}

pub(crate) fn receive<T>(slot: &mut Option<mpsc::Receiver<Result<T>>>) -> Option<Result<T>> {
    let result = match slot.as_ref()?.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Disconnected) => Err(eyre::eyre!("Background operation stopped")),
        Err(mpsc::TryRecvError::Empty) => return None,
    };
    *slot = None;
    Some(result)
}

pub(crate) type Loaded<T> = (u64, Instant, Result<Arc<T>, String>);

/// Drop a deleted resource and prevent in-flight reads from republishing it.
pub(crate) fn forget<T: Send + Sync + 'static>(ctx: &egui::Context, key: egui::Id) {
    ctx.data_mut(|data| {
        data.remove::<Loaded<T>>(key);
        data.remove::<bool>(key.with("stale"));
        data.remove::<Weak<()>>(key.with("loading"));
    });
}

// One background read per slot. Retain the prior frame during refreshes.
// Revision-specific reads share a slot so dragging the slider cannot retain
// every snapshot or launch an unbounded number of concurrent replays.
pub(crate) fn load<T: Send + Sync + 'static>(
    ui: &mut Ui,
    key: egui::Id,
    version: u64,
    interval: Duration,
    read: impl FnOnce(Option<Arc<T>>) -> Result<Arc<T>> + Send + 'static,
) -> Result<Option<Arc<T>>> {
    // Historical views must never show a different revision.
    Ok(
        match load_with_activity(ui, key, version, interval, None, read)? {
            LoadState::Ready(value) => Some(value),
            LoadState::Loading | LoadState::Refreshing(_) => None,
        },
    )
}

pub(crate) fn load_with_activity<T: Send + Sync + 'static>(
    ui: &mut Ui,
    key: egui::Id,
    version: u64,
    interval: Duration,
    activity: Option<(&AppWorkTracker, &CancellationScope, &'static str)>,
    read: impl FnOnce(Option<Arc<T>>) -> Result<Arc<T>> + Send + 'static,
) -> Result<LoadState<T>> {
    let (cached, stale) = ui.data(|d| {
        (
            d.get_temp::<Loaded<T>>(key),
            d.get_temp::<bool>(key.with("stale")).unwrap_or_default(),
        )
    });
    let busy = key.with("loading");
    if (stale
        || cached.as_ref().is_none_or(|(v, at, result)| {
            *v != version
                || at.elapsed()
                    >= if result.is_ok() {
                        interval
                    } else {
                        Duration::from_secs(2)
                    }
        }))
        && let Some(owner) = ui.data_mut(|d| {
            // A cancelled task may never start. Only a live reader owns the slot.
            if d.get_temp::<Weak<()>>(busy)
                .and_then(|w| w.upgrade())
                .is_some()
            {
                None
            } else {
                let owner = Arc::new(());
                d.insert_temp(busy, Arc::downgrade(&owner));
                Some(owner)
            }
        })
    {
        let ctx = ui.ctx().clone();
        let previous = cached
            .as_ref()
            .filter(|(v, _, _)| *v == version)
            .and_then(|(_, _, r)| r.as_ref().ok())
            .cloned();
        let run = move || {
            let result = read(previous).map_err(|e| format!("{e:#}"));
            ctx.data_mut(|d| {
                if d.get_temp::<Weak<()>>(busy)
                    .is_some_and(|w| w.ptr_eq(&Arc::downgrade(&owner)))
                {
                    d.remove::<bool>(key.with("stale"));
                    d.insert_temp(key, (version, Instant::now(), result));
                    d.remove::<Weak<()>>(busy);
                }
            });
            ctx.request_repaint();
        };
        // Periodic refreshes keep showing the last result. Avoid a new
        // activity notification every few hundred milliseconds.
        if let Some((tracker, scope, description)) = activity.filter(|_| cached.is_none()) {
            spawn_read(tracker, scope, description, run)?;
        } else {
            tokio::task::spawn_blocking(run);
        }
    }
    match cached {
        Some((v, _, result)) if v == version && !stale => {
            result.map(LoadState::Ready).map_err(|e| eyre::eyre!(e))
        }
        Some((_, _, Ok(value))) => Ok(LoadState::Refreshing(value)),
        _ => Ok(LoadState::Loading),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teamy_cancellation::CancellationToken;
    use tokio::time::timeout;

    #[test]
    fn pending_revision_preserves_display_without_allocating_widgets() {
        let ctx = egui::Context::default();
        let key = egui::Id::new("rich-steps");
        let owner = Arc::new(());
        ctx.data_mut(|d| {
            let prior: Loaded<Vec<u64>> = (1, Instant::now(), Ok(Arc::new(vec![1])));
            d.insert_temp(key, prior);
            d.insert_temp(key.with("loading"), Arc::downgrade(&owner));
        });
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let y = ui.cursor().min.y;
            let state =
                load_with_activity::<Vec<u64>>(ui, key, 2, Duration::MAX, None, |_| unreachable!())
                    .unwrap();
            assert!(matches!(state,LoadState::Refreshing(steps) if *steps == [1]));
            assert!(
                load::<Vec<u64>>(ui, key, 2, Duration::MAX, |_| unreachable!())
                    .unwrap()
                    .is_none()
            );
            assert_eq!(ui.button("Revision").rect.min.y, y);
        });
        out.textures_delta.clear();
    }

    #[tokio::test]
    async fn initial_read_is_tracked_once_and_reused_across_frames() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let ctx = egui::Context::default();
                let tracker = AppWorkTracker::new();
                let frame = || {
                    let mut value = None;
                    let mut output = ctx.run_ui(Default::default(), |ui| {
                        value = load_with_activity(
                            ui,
                            egui::Id::new("inventory"),
                            0,
                            Duration::MAX,
                            Some((&tracker, &scope, "Loading chats")),
                            |_| Ok(Arc::new(42)),
                        )
                        .unwrap()
                        .visible();
                    });
                    output.textures_delta.clear();
                    value
                };
                // On the current-thread runtime the read cannot start until we yield.
                assert!(frame().is_none());
                assert!(frame().is_none());
                let work = tracker.active_work()?;
                assert_eq!(work.len(), 1);
                assert_eq!(work[0].description, "Loading chats");
                timeout(Duration::from_secs(5), async {
                    while !tracker.is_empty()? {
                        tokio::task::yield_now().await;
                        tracker.prune()?;
                    }
                    eyre::Ok(())
                })
                .await??;
                assert_eq!(frame().as_deref(), Some(&42));
                assert!(tracker.is_empty()?);
                tracker.finish(&scope).await
            })
            .await
    }
}

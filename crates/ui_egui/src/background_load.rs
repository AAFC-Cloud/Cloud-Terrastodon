use cloud_terrastodon_command::app_work::AppWorkTracker;
use eframe::egui::Ui;
use eframe::egui::{self};
use eyre::Result;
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
        let _ = tx.send(task());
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
    load_with_activity(ui, key, version, interval, None, read)
}

pub(crate) fn load_with_activity<T: Send + Sync + 'static>(
    ui: &mut Ui,
    key: egui::Id,
    version: u64,
    interval: Duration,
    activity: Option<(&AppWorkTracker, &CancellationScope, &'static str)>,
    read: impl FnOnce(Option<Arc<T>>) -> Result<Arc<T>> + Send + 'static,
) -> Result<Option<Arc<T>>> {
    let cached = ui
        .data(|d| d.get_temp::<Loaded<T>>(key))
        .filter(|(v, _, _)| *v == version);
    let busy = key.with("loading");
    if cached.as_ref().is_none_or(|(_, at, result)| {
        at.elapsed()
            >= if result.is_ok() {
                interval
            } else {
                Duration::from_secs(2)
            }
    }) && let Some(owner) = ui.data_mut(|d| {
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
    }) {
        let ctx = ui.ctx().clone();
        let previous = cached
            .as_ref()
            .and_then(|(_, _, r)| r.as_ref().ok())
            .cloned();
        let run = move || {
            let result = read(previous).map_err(|e| format!("{e:#}"));
            ctx.data_mut(|d| {
                if d.get_temp::<Weak<()>>(busy)
                    .is_some_and(|w| w.ptr_eq(&Arc::downgrade(&owner)))
                {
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
    if let Some((_, _, result)) = cached {
        return result.map(Some).map_err(|e| eyre::eyre!(e));
    }
    if let Some((_, _, description)) = activity {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(description);
        });
    } else {
        ui.spinner();
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use teamy_cancellation::CancellationToken;
    use tokio::time::timeout;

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
                        .unwrap();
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

use eframe::egui::Ui;
use eframe::egui::{self};
use eyre::Result;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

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
    let cached = ui
        .data(|d| d.get_temp::<Loaded<T>>(key))
        .filter(|(v, _, _)| *v == version);
    let busy = key.with("loading");
    let started = Instant::now();
    if cached.as_ref().is_none_or(|(_, at, result)| {
        at.elapsed()
            >= if result.is_ok() {
                interval
            } else {
                Duration::from_secs(2)
            }
    }) && ui.data_mut(|d| {
        if d.get_temp::<Instant>(busy).is_some() {
            false
        } else {
            d.insert_temp(busy, started);
            true
        }
    }) {
        let ctx = ui.ctx().clone();
        let previous = cached
            .as_ref()
            .and_then(|(_, _, r)| r.as_ref().ok())
            .cloned();
        tokio::task::spawn_blocking(move || {
            let result = read(previous).map_err(|e| format!("{e:#}"));
            ctx.data_mut(|d| {
                if d.get_temp::<Instant>(busy) == Some(started) {
                    d.insert_temp(key, (version, Instant::now(), result));
                    d.remove::<Instant>(busy);
                }
            });
            ctx.request_repaint();
        });
    }
    if let Some((_, _, result)) = cached {
        return result.map(Some).map_err(|e| eyre::eyre!(e));
    }
    ui.spinner();
    Ok(None)
}

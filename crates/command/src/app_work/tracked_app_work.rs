use super::AppWorkTracker;
use super::WorkHandle;
use crate::CancellationErrorExt;
use eyre::Report;
use eyre::Result;
use std::collections::HashMap;
use tokio::task::Id;
use tokio::task::JoinError;
use tokio::task::JoinSet;
use tracing::error;
use tracing::info;
use tracing::info_span;

/// Task ownership and observed failures for one background-work lifetime.
#[derive(Debug, Default)]
pub(super) struct TrackedAppWork {
    pub tasks: JoinSet<Result<()>>,
    pub handles: HashMap<Id, WorkHandle>,
    pub first_error: Option<Report>,
}

impl TrackedAppWork {
    pub fn record_completion(&mut self, result: Result<(Id, Result<()>), JoinError>) {
        let (id, result) = match result {
            Ok((id, result)) => (id, result),
            Err(error) => (error.id(), Err(Report::new(error))),
        };
        let handle = self.handles.remove(&id);
        let work_id = handle.as_ref().map(|handle| handle.work_id);
        let description = handle.map_or_else(|| format!("task {id}"), |handle| handle.description);
        let span = work_id.map(|work_id| {
            info_span!(
                AppWorkTracker::SPAN_NAME,
                work_id = %work_id,
                description = %description,
            )
        });
        let _entered = span.as_ref().map(|span| span.enter());
        if let Err(error) = result {
            if error.is_cancellation() {
                info!(%description, "Background work acknowledged cancellation");
                return;
            }
            let error = error.wrap_err(format!("Background work {description:?} failed"));
            error!(
                ?error,
                "Background work failed; remaining work will still be drained"
            );
            if self.first_error.is_none() {
                self.first_error = Some(error);
            }
        }
    }
}

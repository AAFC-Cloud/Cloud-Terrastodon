use super::AppWorkTracker;
use super::AppboundWorkFinishedMessage;
use super::StateMutator;
use super::WorkCancellationGuard;
use crate::CancellationErrorExt;
use cloud_terrastodon_relative_location::RelativeLocation;
use eyre::eyre;
use std::future::Future;
use std::marker::PhantomData;
use std::panic::Location;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;
use teamy_tracing::DiagnosticReport;
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedSender;
use tracing::debug;
use tracing::error;
use tracing::info;

/// Background work whose factory receives its own linked execution scope.
///
/// Successful results are UI snapshots, so a closed receiver may discard them.
/// Failures are logged and sent to the UI; failure-delivery errors are retained
/// by the task tracker. Required completion is determined by scope deferrals,
/// independently of whether the UI still needs the result.
pub struct Work<State, OnEnqueue, OnWork, WorkFailureMutator, OnFailure>
where
    OnEnqueue: Fn(&mut State),
    OnFailure: Fn(DiagnosticReport) -> WorkFailureMutator + Send + 'static,
    WorkFailureMutator: StateMutator<State> + 'static,
{
    pub location: &'static Location<'static>,
    pub on_enqueue: OnEnqueue,
    pub on_work: OnWork,
    pub on_failure: OnFailure,
    pub description: String,
    pub _marker: PhantomData<State>,
}

impl<State: 'static, OnEnqueue, OnWork, WorkFuture, WorkSuccess, WorkFailureMutator, OnFailure>
    Work<State, OnEnqueue, OnWork, WorkFailureMutator, OnFailure>
where
    OnEnqueue: Fn(&mut State),
    OnWork: FnOnce(CancellationScope) -> WorkFuture + Send + 'static,
    WorkFuture: Future<Output = eyre::Result<WorkSuccess>> + Send + 'static,
    WorkSuccess: StateMutator<State> + 'static,
    OnFailure: Fn(DiagnosticReport) -> WorkFailureMutator + Send + 'static,
    WorkFailureMutator: StateMutator<State> + 'static,
{
    #[track_caller]
    pub fn enqueue(
        self,
        tracker: &AppWorkTracker,
        sender: UnboundedSender<AppboundWorkFinishedMessage<State>>,
        state: &mut State,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        self.enqueue_cancellable(tracker, sender, state, cancellation)
            .map(drop)
    }

    /// Enqueue work whose owner can request cancellation independently of other tasks.
    #[track_caller]
    pub fn enqueue_cancellable(
        self,
        tracker: &AppWorkTracker,
        sender: UnboundedSender<AppboundWorkFinishedMessage<State>>,
        state: &mut State,
        cancellation: &CancellationScope,
    ) -> eyre::Result<CancellationToken> {
        let queued = Arc::new(AtomicBool::new(false));
        let mut cancellation_guard = WorkCancellationGuard::new(
            self.on_failure,
            sender.clone(),
            cancellation.clone(),
            Arc::clone(&queued),
        );
        let scheduled = tracker.spawn_cancellable(
            cancellation,
            &Handle::current(),
            self.description,
            async move |scope| {
                cancellation_guard.attach_scope(scope.clone());
                match (self.on_work)(scope).await {
                    Ok(result) => {
                        cancellation_guard.disarm();
                        let msg =
                            AppboundWorkFinishedMessage::<State>::StateChange(Box::new(result));
                        if sender.send(msg).is_err() {
                            debug!(
                                "UI receiver closed before background work success delivery"
                            );
                        }
                    }
                    Err(error) => {
                        if error.is_cancellation() {
                            let reason = error
                                .chain()
                                .find_map(|cause| cause.downcast_ref::<CancellationError>())
                                .map(|cancelled| cancelled.reason.clone())
                                .unwrap_or_else(|| error.to_string());
                            let report =
                                DiagnosticReport::new(CancellationError::new(reason).into());
                            info!(error = report.as_error(), "Background work cancelled");
                            if let Some(on_failure) = cancellation_guard.take_on_failure() {
                                let state_mutator = (on_failure)(report);
                                // A closed receiver during shutdown is expected; only active
                                // UI pages need the state transition out of Loadable::Loading.
                                let _ = sender.send(
                                    AppboundWorkFinishedMessage::<State>::StateChange(Box::new(
                                        state_mutator,
                                    )),
                                );
                            }
                            return Err(error);
                        }
                        let error = error
                            .wrap_err(format!(
                                "Work location: {}",
                                RelativeLocation::from(self.location)
                            ))
                            .wrap_err("Error encountered in worker thread");
                        // Logging and the UI retain the same report so its handler
                        // and typed causes survive until each surface renders it.
                        let report = DiagnosticReport::new(error);
                        error!(error = report.as_error(), "Background work failed");
                        if let Some(on_failure) = cancellation_guard.take_on_failure() {
                            let state_mutator = (on_failure)(report);
                            sender
                                .send(AppboundWorkFinishedMessage::<State>::StateChange(Box::new(
                                    state_mutator,
                                )))
                                .map_err(|_| {
                                    eyre!(
                                        "Cannot deliver background work failure because its UI receiver closed"
                                    )
                                })?;
                        }
                    }
                }
                Ok(())
            },
        );
        let cancel = scheduled.inspect_err(|error| {
            if !error.is_cancellation() {
                let cause: &(dyn std::error::Error + 'static) = error.as_ref();
                error!(
                    error = cause,
                    work_location = %RelativeLocation::from(self.location),
                    "Could not schedule background work"
                );
            }
        })?;
        queued.store(true, Ordering::Release);
        (self.on_enqueue)(state);
        Ok(cancel)
    }
}

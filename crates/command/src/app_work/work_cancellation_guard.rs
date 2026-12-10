use super::AppboundWorkFinishedMessage;
use super::StateMutator;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;
use tokio::sync::mpsc::UnboundedSender;

/// Delivers a cancellation state update if a [`super::Work`] task is dropped
/// by cooperative poll-boundary cancellation before publishing its own outcome.
pub(super) struct WorkCancellationGuard<State, WorkFailureMutator, OnFailure>
where
    State: 'static,
    OnFailure: Fn(DiagnosticReport) -> WorkFailureMutator + Send + 'static,
    WorkFailureMutator: StateMutator<State> + 'static,
{
    on_failure: Option<OnFailure>,
    sender: UnboundedSender<AppboundWorkFinishedMessage<State>>,
    fallback_scope: CancellationScope,
    child_scope: Option<CancellationScope>,
    queued: Arc<AtomicBool>,
    _marker: PhantomData<fn() -> WorkFailureMutator>,
}

impl<State, WorkFailureMutator, OnFailure>
    WorkCancellationGuard<State, WorkFailureMutator, OnFailure>
where
    State: 'static,
    OnFailure: Fn(DiagnosticReport) -> WorkFailureMutator + Send + 'static,
    WorkFailureMutator: StateMutator<State> + 'static,
{
    pub(super) fn new(
        on_failure: OnFailure,
        sender: UnboundedSender<AppboundWorkFinishedMessage<State>>,
        fallback_scope: CancellationScope,
        queued: Arc<AtomicBool>,
    ) -> Self {
        Self {
            on_failure: Some(on_failure),
            sender,
            fallback_scope,
            child_scope: None,
            queued,
            _marker: PhantomData,
        }
    }

    pub(super) fn attach_scope(&mut self, scope: CancellationScope) {
        self.child_scope = Some(scope);
    }

    pub(super) fn disarm(&mut self) {
        self.on_failure = None;
    }

    pub(super) fn take_on_failure(&mut self) -> Option<OnFailure> {
        self.on_failure.take()
    }
}

impl<State, WorkFailureMutator, OnFailure> Drop
    for WorkCancellationGuard<State, WorkFailureMutator, OnFailure>
where
    State: 'static,
    OnFailure: Fn(DiagnosticReport) -> WorkFailureMutator + Send + 'static,
    WorkFailureMutator: StateMutator<State> + 'static,
{
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        if self.child_scope.is_none() && !self.queued.load(Ordering::Acquire) {
            return;
        }
        let Some(on_failure) = self.on_failure.take() else {
            return;
        };
        let reason = self
            .child_scope
            .as_ref()
            .and_then(CancellationScope::cancellation_reason)
            .or_else(|| self.fallback_scope.cancellation_reason())
            .unwrap_or_else(|| "Background work cancelled".to_owned());
        let report = DiagnosticReport::new(CancellationError::new(reason).into());
        let state_mutator = (on_failure)(report);
        // Best-effort delivery: during app shutdown the UI receiver is already closed.
        let _ = self
            .sender
            .send(AppboundWorkFinishedMessage::<State>::StateChange(Box::new(
                state_mutator,
            )));
    }
}

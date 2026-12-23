use crate::scoped_stop_after_layer::SCOPE_SPAN_NAME;
use crate::scoped_stop_after_layer::register_watcher;
use crate::scoped_stop_after_layer::unregister_watcher;
use std::sync::Arc;
use tracing::Span;
use tracing::info_span;

/// RAII guard for a span-scoped `--stop-after` trigger.
///
/// Instrument the target execution future or block with [`Self::span`]; only
/// spans and events emitted within that span hierarchy can trigger `on_match`.
/// Dropping the guard unregisters the watcher immediately.
pub struct ScopedStopAfterGuard {
    id: u64,
    span: Span,
}

impl ScopedStopAfterGuard {
    /// Register a `--stop-after` pattern watcher bound to a freshly created tracing span.
    pub fn new(pattern: &str, on_match: Arc<dyn Fn(String) + Send + Sync>) -> Self {
        let id = register_watcher(pattern, on_match);
        let span = info_span!(SCOPE_SPAN_NAME, stop_after_id = id);
        Self { id, span }
    }

    /// The tracing span that bounds this watcher's scope.
    pub fn span(&self) -> Span {
        self.span.clone()
    }
}

impl Drop for ScopedStopAfterGuard {
    fn drop(&mut self) {
        unregister_watcher(self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::ScopedStopAfterGuard;
    use crate::ScopedStopAfterLayer;
    use std::sync::Arc;
    use std::sync::Mutex;
    use tracing_subscriber::prelude::*;

    #[test]
    fn stop_after_only_triggers_for_events_and_spans_inside_its_own_scope() {
        let subscriber = tracing_subscriber::registry().with(ScopedStopAfterLayer);
        let stage_one_reasons: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let stage_two_reasons: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

        tracing::subscriber::with_default(subscriber, || {
            let one_target = Arc::clone(&stage_one_reasons);
            let guard_one = ScopedStopAfterGuard::new(
                "checkpoint_reached",
                Arc::new(move |reason| {
                    if let Ok(mut guard) = one_target.lock() {
                        guard.push(reason);
                    }
                }),
            );
            let two_target = Arc::clone(&stage_two_reasons);
            let guard_two = ScopedStopAfterGuard::new(
                "checkpoint_reached",
                Arc::new(move |reason| {
                    if let Ok(mut guard) = two_target.lock() {
                        guard.push(reason);
                    }
                }),
            );

            // An unrelated event outside both scopes must not trigger either watcher.
            tracing::info!("checkpoint_reached");
            assert!(stage_one_reasons.lock().unwrap().is_empty());
            assert!(stage_two_reasons.lock().unwrap().is_empty());

            // An event inside stage one must trigger only stage one.
            guard_one.span().in_scope(|| {
                tracing::info!("checkpoint_reached");
            });
            assert_eq!(stage_one_reasons.lock().unwrap().len(), 1);
            assert!(stage_two_reasons.lock().unwrap().is_empty());

            // Closing a matching child span inside stage two triggers stage two.
            guard_two.span().in_scope(|| {
                let child = tracing::info_span!("checkpoint_reached");
                let _entered = child.enter();
            });
            assert_eq!(stage_two_reasons.lock().unwrap().len(), 1);
            assert!(
                stage_two_reasons.lock().unwrap()[0].contains("tracing span `checkpoint_reached`")
            );
        });
    }
}

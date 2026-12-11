use crate::scoped_stop_after_layer::has_active_watchers;
use tracing::Metadata;
use tracing::Subscriber;
use tracing::subscriber::Interest;
use tracing_subscriber::layer::Context;
use tracing_subscriber::layer::Filter;

/// Per-layer filter for [`crate::ScopedStopAfterLayer`] that reports
/// [`Interest::never`] when no `--stop-after` watcher is active without
/// suppressing sibling layers on the same subscriber.
#[derive(Debug, Default, Clone, Copy)]
pub struct ScopedStopAfterFilter;

impl<S: Subscriber> Filter<S> for ScopedStopAfterFilter {
    fn enabled(&self, _meta: &Metadata<'_>, _cx: &Context<'_, S>) -> bool {
        has_active_watchers()
    }

    fn callsite_enabled(&self, _meta: &'static Metadata<'static>) -> Interest {
        if has_active_watchers() {
            Interest::always()
        } else {
            Interest::never()
        }
    }
}

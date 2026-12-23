use crate::scoped_stop_after_spec::ScopedStopAfterSpec;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

/// One active span-scoped `--stop-after` trigger registered for a single execution unit.
pub(crate) struct ScopedStopAfterWatcher {
    pub id: u64,
    pub spec: ScopedStopAfterSpec,
    triggered: AtomicBool,
    on_match: Arc<dyn Fn(String) + Send + Sync>,
}

impl ScopedStopAfterWatcher {
    pub fn new(
        id: u64,
        spec: ScopedStopAfterSpec,
        on_match: Arc<dyn Fn(String) + Send + Sync>,
    ) -> Self {
        Self {
            id,
            spec,
            triggered: AtomicBool::new(false),
            on_match,
        }
    }

    pub fn is_triggered(&self) -> bool {
        self.triggered.load(Ordering::Acquire)
    }

    pub fn trigger(&self, reason: String) {
        if !self.triggered.swap(true, Ordering::AcqRel) {
            (self.on_match)(reason);
        }
    }
}

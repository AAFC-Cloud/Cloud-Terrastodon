/// Span extension tagging a `shell_stage_stop_after` tracing span with its watcher ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScopedStopAfterSpanId(pub u64);

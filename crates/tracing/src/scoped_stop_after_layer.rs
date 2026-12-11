use crate::scoped_stop_after_field_visitor::ScopedStopAfterFieldVisitor;
use crate::scoped_stop_after_span_id::ScopedStopAfterSpanId;
use crate::scoped_stop_after_spec::ScopedStopAfterSpec;
use crate::scoped_stop_after_watcher::ScopedStopAfterWatcher;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::RwLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use tracing::Event;
use tracing::Id;
use tracing::Subscriber;
use tracing::span::Attributes;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

pub(crate) const SCOPE_SPAN_NAME: &str = "shell_stage_stop_after";

static NEXT_WATCHER_ID: AtomicU64 = AtomicU64::new(1);
static ACTIVE_WATCHER_COUNT: AtomicUsize = AtomicUsize::new(0);
static WATCHERS: OnceLock<RwLock<Vec<Arc<ScopedStopAfterWatcher>>>> = OnceLock::new();

fn watchers() -> &'static RwLock<Vec<Arc<ScopedStopAfterWatcher>>> {
    WATCHERS.get_or_init(|| RwLock::new(Vec::new()))
}

pub(crate) fn has_active_watchers() -> bool {
    ACTIVE_WATCHER_COUNT.load(Ordering::Acquire) > 0
}

pub(crate) fn register_watcher(
    pattern: &str,
    on_match: Arc<dyn Fn(String) + Send + Sync>,
) -> u64 {
    let id = NEXT_WATCHER_ID.fetch_add(1, Ordering::Relaxed);
    let watcher = Arc::new(ScopedStopAfterWatcher::new(
        id,
        ScopedStopAfterSpec::parse(pattern),
        on_match,
    ));
    if let Ok(mut guard) = watchers().write() {
        guard.push(watcher);
    }
    let previous = ACTIVE_WATCHER_COUNT.fetch_add(1, Ordering::AcqRel);
    if previous == 0 {
        tracing::callsite::rebuild_interest_cache();
    }
    id
}

pub(crate) fn unregister_watcher(id: u64) {
    let mut removed = false;
    if let Ok(mut guard) = watchers().write() {
        let before = guard.len();
        guard.retain(|watcher| watcher.id != id);
        removed = guard.len() != before;
    }
    if removed {
        let previous = ACTIVE_WATCHER_COUNT.fetch_sub(1, Ordering::AcqRel);
        if previous == 1 {
            tracing::callsite::rebuild_interest_cache();
        }
    }
}

/// Process-level tracing layer that routes `--stop-after` span and event matches
/// strictly to the matching execution stage's `shell_stage_stop_after` span scope.
///
/// When no stage has registered a `--stop-after` guard, the layer reports
/// [`Interest::never`] so regular execution pays no extra tracing cost.
#[derive(Debug, Default, Clone, Copy)]
pub struct ScopedStopAfterLayer;

impl ScopedStopAfterLayer {
    fn matching_watchers_for_ids(watch_ids: &[u64]) -> Vec<Arc<ScopedStopAfterWatcher>> {
        if watch_ids.is_empty() {
            return Vec::new();
        }
        let Ok(guard) = watchers().read() else {
            return Vec::new();
        };
        guard
            .iter()
            .filter(|watcher| !watcher.is_triggered() && watch_ids.contains(&watcher.id))
            .cloned()
            .collect()
    }
}

impl<S> Layer<S> for ScopedStopAfterLayer
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        if attrs.metadata().name() != SCOPE_SPAN_NAME {
            return;
        }
        let mut visitor = ScopedStopAfterFieldVisitor::default();
        attrs.record(&mut visitor);
        if let Some(watch_id) = visitor.stop_after_id
            && let Some(span) = ctx.span(id)
        {
            span.extensions_mut().insert(ScopedStopAfterSpanId(watch_id));
        }
    }

    fn on_close(&self, id: Id, ctx: Context<'_, S>) {
        if ACTIVE_WATCHER_COUNT.load(Ordering::Acquire) == 0 {
            return;
        }
        let Some(span) = ctx.span(&id) else {
            return;
        };
        if span.metadata().name() == SCOPE_SPAN_NAME {
            return;
        }
        let mut watch_ids = Vec::new();
        if let Some(scope) = ctx.span_scope(&id) {
            for ancestor in scope {
                if let Some(tag) = ancestor.extensions().get::<ScopedStopAfterSpanId>() {
                    watch_ids.push(tag.0);
                }
            }
        }
        let candidates = Self::matching_watchers_for_ids(&watch_ids);
        let metadata = span.metadata();
        for watcher in candidates {
            if watcher.spec.matches(metadata) {
                watcher.trigger(format!(
                    "Operation cancelled after --stop-after matched tracing span `{}`",
                    metadata.name()
                ));
            }
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        if ACTIVE_WATCHER_COUNT.load(Ordering::Acquire) == 0 {
            return;
        }
        let mut watch_ids = Vec::new();
        if let Some(scope) = ctx.event_scope(event) {
            for ancestor in scope {
                if let Some(tag) = ancestor.extensions().get::<ScopedStopAfterSpanId>() {
                    watch_ids.push(tag.0);
                }
            }
        }
        let candidates = Self::matching_watchers_for_ids(&watch_ids);
        if candidates.is_empty() {
            return;
        }
        let mut fields = ScopedStopAfterFieldVisitor::default();
        event.record(&mut fields);
        let metadata = event.metadata();
        for watcher in candidates {
            let matches = watcher.spec.matches(metadata)
                || fields
                    .message
                    .as_deref()
                    .is_some_and(|message| watcher.spec.matches_message(message));
            if matches {
                watcher.trigger(format!(
                    "Operation cancelled after --stop-after matched tracing event `{}`",
                    fields
                        .message
                        .as_deref()
                        .unwrap_or_else(|| metadata.name())
                ));
            }
        }
    }
}

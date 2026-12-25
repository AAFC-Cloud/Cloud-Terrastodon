/// Local feedback while commits are in flight. Only a content change
/// invalidates redo. When stepping through history the worker resolves
/// availability against the newest committed revision in command order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CanvasHistoryHint {
    Edited,
    Traversing,
}

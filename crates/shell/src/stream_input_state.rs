/// A pending assignment fixes which transformed rows belong to the saved
/// value. Finish that prefix before applying another consuming operation.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum StreamInputState {
    #[default]
    Source,
    Queued,
    Saving,
}

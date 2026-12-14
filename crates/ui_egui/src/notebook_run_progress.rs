/// The scheduler releases the next cell only at a confirmed completion or admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotebookRunProgress {
    Waiting,
    Background,
    Complete,
    Stopped,
}

use cloud_terrastodon_shell::PublishedStream;
use tokio::sync::oneshot;

/// Scoped to a single execution. Dropping the receiver disconnects stale prompts and bindings.
pub(super) enum NotebookCellEvent {
    Pause {
        label: String,
        resume: oneshot::Sender<()>,
    },
    Stream {
        background: bool,
        binding: Option<String>,
        value: PublishedStream,
    },
}

use cloud_terrastodon_app::CliOutput;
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
        value: Box<CliOutput>,
    },
}

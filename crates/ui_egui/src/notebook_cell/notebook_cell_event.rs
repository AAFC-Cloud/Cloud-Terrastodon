use cloud_terrastodon_shell::PublishedStream;
use cloud_terrastodon_shell::ShellPipelineTrace;
use tokio::sync::oneshot;

/// Scoped to a single execution. Dropping the receiver disconnects stale prompts and bindings.
pub(super) enum NotebookCellEvent {
    Trace(ShellPipelineTrace),
    Solicit(super::notebook_input::NotebookInput),
    Pick(super::notebook_picker::NotebookPicker),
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

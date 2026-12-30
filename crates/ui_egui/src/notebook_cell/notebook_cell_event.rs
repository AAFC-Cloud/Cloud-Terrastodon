use super::notebook_cell_permission_stage::NotebookCellPermissionStage;
use super::notebook_cell_permissions::NotebookCellPermissions;
use super::notebook_input::NotebookInput;
use super::notebook_picker::NotebookPicker;
use cloud_terrastodon_shell::PublishedStream;
use cloud_terrastodon_shell::ShellPipelineTrace;
use tokio::sync::oneshot;

/// Scoped to a single execution. Dropping the receiver disconnects stale prompts and bindings.
pub(super) enum NotebookCellEvent {
    Trace(ShellPipelineTrace),
    Solicit(NotebookInput),
    Pick(Box<NotebookPicker>),
    PermissionsPreflight(NotebookCellPermissions),
    Permission(NotebookCellPermissionStage),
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

use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;

/// Restore a revision as a new, undoable history entry.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawRestoreArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    #[facet(figue::positional)]
    pub revision: u64,
}

impl ExcalidrawRestoreArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasSummary> {
        Ok(store
            .change_history(
                &store.open(self.id)?,
                CanvasHistoryAction::Restore(self.revision),
            )?
            .summary)
    }
}

register_canvas_operation!(ExcalidrawRestoreArgs, CanvasSummary, [Read, Write]);

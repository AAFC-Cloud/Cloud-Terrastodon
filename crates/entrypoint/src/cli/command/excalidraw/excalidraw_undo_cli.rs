use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;

/// Undo one saved edit, including after a restart.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawUndoArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
}

impl ExcalidrawUndoArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasSummary> {
        Ok(store
            .change_history(&store.open(self.id)?, CanvasHistoryAction::Undo)?
            .summary)
    }
}

register_canvas_operation!(ExcalidrawUndoArgs, CanvasSummary, [Read, Write]);

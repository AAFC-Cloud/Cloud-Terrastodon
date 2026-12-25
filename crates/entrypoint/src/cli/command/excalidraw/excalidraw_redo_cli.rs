use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;

/// Reapply a previously undone edit.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawRedoArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
}

impl ExcalidrawRedoArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasSummary> {
        Ok(store
            .change_history(&store.open(self.id)?, CanvasHistoryAction::Redo)?
            .summary)
    }
}

register_canvas_operation!(ExcalidrawRedoArgs, CanvasSummary, [Read, Write]);

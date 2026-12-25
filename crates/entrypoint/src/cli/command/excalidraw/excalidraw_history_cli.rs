use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasRevision;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;

/// List all revisions, including undo, redo and restore steps.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawHistoryArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
}

impl ExcalidrawHistoryArgs {
    fn perform(
        self,
        store: &CanvasStore,
        _scope: &CancellationScope,
    ) -> Result<Vec<CanvasRevision>> {
        store.history(self.id)
    }
}

register_canvas_operation!(ExcalidrawHistoryArgs, Vec<CanvasRevision>, [Read]);

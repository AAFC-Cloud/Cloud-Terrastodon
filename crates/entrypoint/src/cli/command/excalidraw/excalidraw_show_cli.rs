use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasInspection;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;

/// Inspect the visible elements, IDs, selection, revision and last viewport.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawShowArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// Read this revision without restoring it. Uses the current saved viewport.
    #[facet(figue::named)]
    pub revision: Option<u64>,
}

impl ExcalidrawShowArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasInspection> {
        Ok(store.open_at(self.id, self.revision)?.into())
    }
}

register_canvas_operation!(ExcalidrawShowArgs, CanvasInspection, [Read]);

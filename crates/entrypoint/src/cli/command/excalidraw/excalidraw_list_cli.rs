use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasInventory;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;

/// List recently edited managed drawings and their saved viewports.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawListArgs {}

impl ExcalidrawListArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasInventory> {
        store.list()
    }
}

register_canvas_operation!(ExcalidrawListArgs, CanvasInventory, [Read]);

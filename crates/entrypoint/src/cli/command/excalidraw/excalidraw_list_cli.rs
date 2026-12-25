use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;

/// List recently edited managed drawings and their saved viewports.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawListArgs {}

impl ExcalidrawListArgs {
    fn perform(
        self,
        store: &CanvasStore,
        _scope: &CancellationScope,
    ) -> Result<Vec<CanvasSummary>> {
        store.list()
    }
}

register_canvas_operation!(ExcalidrawListArgs, Vec<CanvasSummary>, [Read]);

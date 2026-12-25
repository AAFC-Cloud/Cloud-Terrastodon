use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasDiscovery;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;

/// Find validated scenes under explicitly configured roots only.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawDiscoverArgs {}

impl ExcalidrawDiscoverArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasDiscovery> {
        store.discover(scope)
    }
}

register_canvas_operation!(ExcalidrawDiscoverArgs, CanvasDiscovery, [Read]);

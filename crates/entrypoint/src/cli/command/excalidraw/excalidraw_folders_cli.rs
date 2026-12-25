use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// List configured local discovery roots.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawFoldersArgs {}

impl ExcalidrawFoldersArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<Vec<PathBuf>> {
        store.folders()
    }
}

register_canvas_operation!(ExcalidrawFoldersArgs, Vec<PathBuf>, [Read]);

use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Stop discovering a folder without deleting its files.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawRemoveFolderArgs {
    #[facet(figue::positional)]
    pub path: PathBuf,
}

impl ExcalidrawRemoveFolderArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<Vec<PathBuf>> {
        scope.with_deferral("Updating canvas discovery folders", |_| {
            store.configure_folder(&self.path, false)
        })
    }
}

register_canvas_operation!(ExcalidrawRemoveFolderArgs, Vec<PathBuf>, [Read, Write]);

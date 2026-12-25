use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Add a discovery root without changing its contents.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawAddFolderArgs {
    #[facet(figue::positional)]
    pub path: PathBuf,
}

impl ExcalidrawAddFolderArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<Vec<PathBuf>> {
        scope.with_deferral("Updating canvas discovery folders", |_| {
            store.configure_folder(&self.path, true)
        })
    }
}

register_canvas_operation!(ExcalidrawAddFolderArgs, Vec<PathBuf>, [Read, Write]);

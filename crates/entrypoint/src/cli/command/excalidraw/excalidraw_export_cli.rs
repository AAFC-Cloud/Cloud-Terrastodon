use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasExport;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Create a portable drawing in a new file. The extension selects the format.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawExportArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// New .excalidraw, .json or .canvas destination.
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Allow approximate JSON Canvas shapes, integer geometry and routed edges.
    #[facet(figue::named, default)]
    pub allow_lossy: bool,
}

impl ExcalidrawExportArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasExport> {
        store.export(&store.open(self.id)?, &self.path, self.allow_lossy)
    }
}

register_canvas_operation!(ExcalidrawExportArgs, CanvasExport, [Read, Write]);

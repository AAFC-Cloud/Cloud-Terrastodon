use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Import a local Excalidraw, embedded PNG/SVG or JSON Canvas file without changing it.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawImportArgs {
    /// Input drawing. The original is never overwritten.
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Restore verified images from the matching .canvas.assets folder. Other references stay inert.
    #[facet(figue::named, default)]
    pub with_assets: bool,
}

impl ExcalidrawImportArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let snapshot = if self.with_assets {
            store.import_with_assets(&self.path, scope)?
        } else {
            store.import_scoped(&self.path, scope)?
        };
        Ok(snapshot.summary)
    }
}

register_canvas_operation!(ExcalidrawImportArgs, CanvasSummary, [Read, Write]);

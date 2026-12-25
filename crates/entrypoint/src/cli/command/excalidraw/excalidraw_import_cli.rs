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
}

impl ExcalidrawImportArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasSummary> {
        Ok(store.import(&self.path)?.summary)
    }
}

register_canvas_operation!(ExcalidrawImportArgs, CanvasSummary, [Read, Write]);

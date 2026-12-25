use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Write just the selection, including original images, to a new file.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawCopyElementsArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// New Excalidraw clipboard JSON destination.
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Remove the selection after successfully publishing the clipboard file.
    #[facet(figue::named, default)]
    pub cut: bool,
}

impl ExcalidrawCopyElementsArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.open(self.id)?;
        scope.with_deferral("Publishing the canvas selection", |_| {
            Ok(store.copy_elements_to(&base, &self.path, self.cut)?.summary)
        })
    }
}

register_canvas_operation!(ExcalidrawCopyElementsArgs, CanvasSummary, [Read, Write]);

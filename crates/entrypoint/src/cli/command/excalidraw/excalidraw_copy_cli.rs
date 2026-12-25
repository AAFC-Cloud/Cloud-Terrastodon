use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use cloud_terrastodon_excalidraw::CanvasTitle;
use eyre::Result;
use facet::Facet;

/// Copy a drawing into a new resource with a fresh undo history.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawCopyArgs {
    /// Drawing to copy.
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// Display name of the new drawing.
    #[facet(figue::positional)]
    pub title: CanvasTitle,
    /// Copy a previous revision without restoring it first.
    #[facet(figue::named)]
    pub revision: Option<u64>,
}

impl ExcalidrawCopyArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let source = store.open_at(self.id, self.revision)?;
        scope.with_deferral("Saving a canvas copy", |_| {
            Ok(store.save_copy(self.title, &source.document)?.summary)
        })
    }
}

register_canvas_operation!(ExcalidrawCopyArgs, CanvasSummary, [Read, Write]);

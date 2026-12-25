use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasImageCheck;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;

/// Check original image integrity, dimensions and display support, grouped by source.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawImagesArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// Inspect this revision without restoring it.
    #[facet(figue::named)]
    pub revision: Option<u64>,
    /// Check only elements intersecting the last saved viewport.
    #[facet(figue::named, default)]
    pub current_view: bool,
}

impl ExcalidrawImagesArgs {
    fn perform(
        self,
        store: &CanvasStore,
        scope: &CancellationScope,
    ) -> Result<Vec<CanvasImageCheck>> {
        let snapshot = store.open_at(self.id, self.revision)?;
        store
            .assets()
            .check_images(&snapshot.document, self.current_view, scope)
    }
}

register_canvas_operation!(ExcalidrawImagesArgs, Vec<CanvasImageCheck>, [Read]);

use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasScene;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;

/// Create a blank drawing in the local canvas library.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawNewArgs {
    /// Display name of the new document.
    #[facet(figue::positional)]
    pub title: String,
}

impl ExcalidrawNewArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let scene = CanvasScene::blank()?;
        scope.with_deferral("Creating a canvas", |_| {
            Ok(store.create(self.title, None, scene)?.summary)
        })
    }
}

register_canvas_operation!(ExcalidrawNewArgs, CanvasSummary, [Read, Write]);

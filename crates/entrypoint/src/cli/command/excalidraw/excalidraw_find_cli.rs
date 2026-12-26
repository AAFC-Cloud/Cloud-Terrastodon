use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasTextMatch;
use eyre::Result;
use facet::Facet;

/// Search a drawing without changing its selection, viewport or history.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawFindArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// Case-insensitive literal text. Quote phrases containing spaces.
    /// Place -- before text beginning with a dash, after any options.
    #[facet(figue::positional)]
    pub query: String,
    /// Search a saved revision without restoring it.
    #[facet(figue::named)]
    pub revision: Option<u64>,
}

impl ExcalidrawFindArgs {
    fn perform(
        self,
        store: &CanvasStore,
        scope: &CancellationScope,
    ) -> Result<Vec<CanvasTextMatch>> {
        let snapshot = store.open_at(self.id, self.revision)?;
        scope.bail_if_cancelled()?;
        Ok(snapshot.document.find_text(&self.query))
    }
}

register_canvas_operation!(ExcalidrawFindArgs, Vec<CanvasTextMatch>, [Read]);

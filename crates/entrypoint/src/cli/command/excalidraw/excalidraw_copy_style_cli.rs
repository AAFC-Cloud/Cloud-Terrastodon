use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::ExcalidrawElementId;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Read the paint without changing the drawing, selection or system clipboard.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawCopyStyleArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// Read this element by ID. Defaults to the first selection in drawing order.
    #[facet(figue::named)]
    pub element: Option<ExcalidrawElementId>,
    /// Read a saved revision. Older revisions require --element.
    #[facet(figue::named)]
    pub revision: Option<u64>,
}

impl ExcalidrawCopyStyleArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<Vec<CanvasAction>> {
        let mut document = store.open_at(self.id, self.revision)?.document;
        scope.bail_if_cancelled()?;
        if let Some(id) = self.element {
            document = document.apply(&[CanvasAction::Select { ids: vec![id] }])?;
        }
        ensure!(
            !document.selection.is_empty(),
            "Select an element or specify --element with an ID from excalidraw show"
        );
        Ok(vec![CanvasAction::PasteStyle {
            style: Box::new(document.copied_style()?),
        }])
    }
}

register_canvas_operation!(ExcalidrawCopyStyleArgs, Vec<CanvasAction>, [Read]);

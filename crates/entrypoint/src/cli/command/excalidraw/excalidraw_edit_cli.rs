use super::canvas_operation::register_canvas_operation;
use super::excalidraw_edit_actions_argument_cli::ExcalidrawEditActionsArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;

/// Apply one atomic batch of typed drawing actions. See docs/native-canvas.md.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawEditArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// JSON array of actions with an op field. New elements are selected automatically.
    #[facet(figue::named)]
    pub actions: ExcalidrawEditActionsArgument,
}

impl ExcalidrawEditArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.open(self.id)?;
        let actions = self.actions.as_slice();
        let next = store
            .assets()
            .prepare_edit(&base.document, actions, Some(scope))?;
        scope.with_deferral("Saving canvas edits", |_| {
            Ok(store
                .commit(&base, next, CanvasAction::label(actions))?
                .summary)
        })
    }
}

register_canvas_operation!(ExcalidrawEditArgs, CanvasSummary, [Read, Write]);

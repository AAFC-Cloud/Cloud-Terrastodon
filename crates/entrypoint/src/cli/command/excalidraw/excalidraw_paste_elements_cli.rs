use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Context;
use eyre::Result;
use facet::Facet;
use std::fs;
use std::path::PathBuf;

/// Insert the visible elements from a clipboard file as one undoable edit.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawPasteElementsArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// File containing Excalidraw clipboard JSON or a complete Excalidraw scene.
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Center X in world coordinates. Defaults to the viewport center.
    #[facet(figue::named)]
    pub x: Option<f64>,
    /// Center Y in world coordinates. Defaults to the viewport center.
    #[facet(figue::named)]
    pub y: Option<f64>,
}

impl ExcalidrawPasteElementsArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.open(self.id)?;
        let [x, y] = base.document.viewport.center;
        let at = [self.x.unwrap_or(x), self.y.unwrap_or(y)];
        scope.bail_if_cancelled()?;
        let text = fs::read_to_string(&self.path)
            .wrap_err_with(|| format!("Reading {}", self.path.display()))?;
        scope.bail_if_cancelled()?;
        Ok(store.paste_elements(&base, &text, at, scope)?.summary)
    }
}

register_canvas_operation!(ExcalidrawPasteElementsArgs, CanvasSummary, [Read, Write]);

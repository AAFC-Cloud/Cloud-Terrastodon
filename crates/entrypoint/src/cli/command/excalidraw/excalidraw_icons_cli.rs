use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;

/// Search linked CT icons with fuzzy matching.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawIconsArgs {
    /// Name or category. Omit to list all available icons.
    #[facet(figue::positional)]
    pub query: Option<String>,
}

impl ExcalidrawIconsArgs {
    fn perform(self, _store: &CanvasStore, _scope: &CancellationScope) -> Result<Vec<CanvasIcon>> {
        CanvasIcon::search(self.query.as_deref().unwrap_or_default())
    }
}

register_canvas_operation!(ExcalidrawIconsArgs, Vec<CanvasIcon>, []);

use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_ui_egui::canvas::CanvasShortcut;
use eyre::Result;
use facet::Facet;

/// Search the native canvas keyboard shortcuts and gestures.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawShortcutsArgs {
    /// Match section, action or keys. Quote a phrase like "zoom -". Omit to list all.
    #[facet(figue::positional)]
    pub query: Option<String>,
}

impl ExcalidrawShortcutsArgs {
    fn perform(
        self,
        _store: &CanvasStore,
        _scope: &CancellationScope,
    ) -> Result<Vec<CanvasShortcut>> {
        Ok(CanvasShortcut::search(
            self.query.as_deref().unwrap_or_default(),
        ))
    }
}

register_canvas_operation!(ExcalidrawShortcutsArgs, Vec<CanvasShortcut>, []);

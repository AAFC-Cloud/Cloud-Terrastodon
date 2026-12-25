use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasExport;
use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Create a portable drawing in a new file. The extension selects the format.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawExportArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// New .excalidraw, .json, .canvas, .png or .svg destination.
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Read this revision without restoring it. Uses the current saved viewport.
    #[facet(figue::named)]
    pub revision: Option<u64>,
    /// Allow approximate JSON Canvas shapes, integer geometry and routed edges.
    #[facet(figue::named, default)]
    pub allow_lossy: bool,
    /// Embed the complete editable scene in PNG/SVG, including deleted and offscreen content.
    #[facet(figue::named, default)]
    pub embed_scene: bool,
    /// Render only the last saved viewport for PNG/SVG.
    #[facet(figue::named, default)]
    pub current_view: bool,
    /// Positive image scale multiplier for PNG/SVG.
    #[facet(figue::named)]
    pub scale: Option<f64>,
}

impl ExcalidrawExportArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasExport> {
        let snapshot = store.open_at(self.id, self.revision)?;
        let options = CanvasExportOptions {
            allow_lossy: self.allow_lossy,
            embed_scene: self.embed_scene,
            current_view: self.current_view,
            scale: self.scale,
        };
        scope.with_deferral("Exporting a canvas", |_| {
            store.export_with(&snapshot, &self.path, options)
        })
    }
}

register_canvas_operation!(ExcalidrawExportArgs, CanvasExport, [Read, Write]);

use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasExport;
use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::CanvasExportRegion;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Result;
use eyre::bail;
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
    /// Render only selected elements and attached text to PNG/SVG. Requires
    /// a current selection. Cannot combine with --current-view or --embed-scene.
    #[facet(figue::named, default)]
    pub selection: bool,
    /// Positive image scale multiplier for PNG/SVG.
    #[facet(figue::named)]
    pub scale: Option<f64>,
}

impl ExcalidrawExportArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasExport> {
        let region = match (self.current_view, self.selection) {
            (false, false) => CanvasExportRegion::All,
            (true, false) => CanvasExportRegion::View,
            (false, true) => CanvasExportRegion::Selection,
            (true, true) => {
                bail!("Choose either --selection or --current-view");
            }
        };
        let snapshot = store.open_at(self.id, self.revision)?;
        let options = CanvasExportOptions {
            allow_lossy: self.allow_lossy,
            embed_scene: self.embed_scene,
            region,
            scale: self.scale,
        };
        store.export(&snapshot, &self.path, options, scope)
    }
}

register_canvas_operation!(ExcalidrawExportArgs, CanvasExport, [Read, Write]);

#[test]
fn incompatible_image_areas_fail_before_opening_a_document() -> Result<()> {
    use cloud_terrastodon_command::CancellationToken;

    let temp = tempfile::tempdir()?;
    let root = temp.path().join("library");
    let path = temp.path().join("selection.png");
    let store = CanvasStore::new(root.clone());
    let args = ExcalidrawExportArgs {
        id: CanvasId::new(),
        path: path.clone(),
        revision: None,
        allow_lossy: false,
        embed_scene: false,
        current_view: true,
        selection: true,
        scale: None,
    };
    let error = CancellationToken::new()
        .with_scope(|scope| args.perform(&store, &scope))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Choose either --selection or --current-view")
    );
    assert!(!path.try_exists()?);
    assert!(!root.try_exists()?);
    Ok(())
}

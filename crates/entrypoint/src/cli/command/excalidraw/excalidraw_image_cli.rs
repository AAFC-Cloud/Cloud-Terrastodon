use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Insert an original PNG, JPEG, GIF, WebP, BMP or ICO into the managed drawing.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawImageArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// Local file to embed. Animated images display as a still.
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Center X in world coordinates. Defaults to the viewport center.
    #[facet(figue::named)]
    pub x: Option<f64>,
    /// Center Y in world coordinates. Defaults to the viewport center.
    #[facet(figue::named)]
    pub y: Option<f64>,
    /// Display width in world units. Preserves the source aspect ratio.
    #[facet(figue::named)]
    pub width: Option<f64>,
}

impl ExcalidrawImageArgs {
    fn perform(self, store: &CanvasStore, _scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.open(self.id)?;
        let image = CanvasImage::read(&store.assets(), &self.path)?;
        Ok(image
            .insert(store, &base, self.x, self.y, self.width)?
            .summary)
    }
}

register_canvas_operation!(ExcalidrawImageArgs, CanvasSummary, [Read, Write]);

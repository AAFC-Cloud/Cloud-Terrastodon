use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasCoordinate;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasImageInput;
use cloud_terrastodon_excalidraw::CanvasImageWidth;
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
    pub x: Option<CanvasCoordinate>,
    /// Center Y in world coordinates. Defaults to the viewport center.
    #[facet(figue::named)]
    pub y: Option<CanvasCoordinate>,
    /// Display width in world units. Preserves the source aspect ratio.
    #[facet(figue::named)]
    pub width: Option<CanvasImageWidth>,
}

impl ExcalidrawImageArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.open(self.id)?;
        let view = base.document.viewport;
        let center = view.insertion_point(
            self.x.map(CanvasCoordinate::get),
            self.y.map(CanvasCoordinate::get),
        )?;
        scope.bail_if_cancelled()?;
        let image = CanvasImageInput::read(&self.path)?;
        let bounds = CanvasImage::placement(
            image.size(),
            view,
            center,
            self.width.map(CanvasImageWidth::get),
        )?;
        scope.with_deferral("Saving a canvas image", |_| {
            Ok(image
                .save(&store.assets())?
                .insert_at(store, &base, bounds)?
                .summary)
        })
    }
}

register_canvas_operation!(ExcalidrawImageArgs, CanvasSummary, [Read, Write]);

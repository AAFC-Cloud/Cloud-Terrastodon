use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasCoordinate;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasIconKey;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasImageWidth;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use eyre::Result;
use facet::Facet;

/// Insert a CT registry icon as a portable vector image.
#[derive(Clone, Debug, Facet)]
pub struct ExcalidrawIconArgs {
    #[facet(figue::positional)]
    pub id: CanvasId,
    /// Icon key returned by excalidraw icons.
    #[facet(figue::positional)]
    pub key: CanvasIconKey,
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

impl ExcalidrawIconArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.open(self.id)?;
        let center = base.document.viewport.insertion_point(
            self.x.map(CanvasCoordinate::get),
            self.y.map(CanvasCoordinate::get),
        )?;
        scope.with_deferral("Saving a canvas icon", |_| {
            Ok(CanvasIcon::insert(
                store,
                &base,
                self.key,
                center,
                self.width.map(CanvasImageWidth::get),
            )?
            .summary)
        })
    }
}

register_canvas_operation!(ExcalidrawIconArgs, CanvasSummary, [Read, Write]);

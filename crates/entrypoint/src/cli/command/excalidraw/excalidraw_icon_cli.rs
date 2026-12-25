use super::canvas_operation::register_canvas_operation;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasId;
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
    pub key: String,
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

impl ExcalidrawIconArgs {
    fn perform(self, store: &CanvasStore, scope: &CancellationScope) -> Result<CanvasSummary> {
        let base = store.open(self.id)?;
        scope.with_deferral("Saving a canvas icon", |_| {
            let image = CanvasIcon::prepare(&store.assets(), &self.key)?;
            Ok(image
                .insert(store, &base, self.x, self.y, self.width)?
                .summary)
        })
    }
}

register_canvas_operation!(ExcalidrawIconArgs, CanvasSummary, [Read, Write]);

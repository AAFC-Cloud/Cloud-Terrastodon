use super::CanvasDocument;
use super::CanvasViewport;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Explicit format tradeoffs. Images are flattened by default. Embedding
/// includes the complete source, including hidden records and original files.
#[derive(Clone, Copy, Debug, Default, Facet, PartialEq)]
pub struct CanvasExportOptions {
    pub allow_lossy: bool,
    pub embed_scene: bool,
    pub current_view: bool,
    /// Render selected owners and their labels without any scene metadata.
    #[facet(default)]
    pub selection_only: bool,
    pub scale: Option<f64>,
}

impl CanvasExportOptions {
    /// The shared frame for the preview and the static renderers. Use the
    /// exact saved size for current-view export, including at fractional zoom.
    /// Round only the final pixel dimensions to avoid a one-pixel overshoot.
    pub fn output_view(self, doc: &CanvasDocument) -> Result<CanvasViewport> {
        ensure!(
            !(self.selection_only && self.current_view),
            "Choose either selection or saved viewport"
        );
        ensure!(
            !(self.selection_only && self.embed_scene),
            "Selection export cannot include the complete editable scene"
        );
        let ratio = self.scale.unwrap_or(1.);
        let mut view = if self.current_view {
            doc.viewport
        } else {
            let bounds = if self.selection_only {
                doc.drawing()
                    .selected_bounds(&doc.selection)
                    .ok_or_else(|| eyre!("Select elements in the current revision first"))?
                    .expand(16.)
            } else {
                doc.drawing()
                    .bounds()
                    .map(|b| b.expand(16.))
                    .unwrap_or_else(|| doc.viewport.bounds())
            };
            CanvasViewport {
                center: bounds.center(),
                zoom: 1.,
                size: [bounds.width, bounds.height],
            }
        };
        view.zoom *= ratio;
        view.size = view.size.map(|size| size * ratio);
        view.validate()?;
        ensure!(
            view.size.iter().all(|&n| n <= f64::from(i32::MAX)),
            "Choose a smaller view or a valid positive export scale"
        );
        Ok(view)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasExportOptions);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasScene;

    #[test]
    fn fractional_zoom_keeps_the_exact_output_crop() -> Result<()> {
        let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
        doc.viewport = CanvasViewport {
            center: [-380., 22.],
            zoom: 0.57,
            size: [1210., 751.],
        };
        let options = CanvasExportOptions {
            current_view: true,
            scale: Some(2.),
            ..Default::default()
        };
        let frame = options.output_view(&doc)?;
        assert_eq!(frame.size, [2420., 1502.]);
        assert_eq!(frame.bounds(), doc.viewport.bounds());
        for bad in [-1., 0., f64::NAN, f64::INFINITY, 1e23] {
            assert!(
                CanvasExportOptions {
                    scale: Some(bad),
                    ..options
                }
                .output_view(&doc)
                .is_err()
            );
        }
        Ok(())
    }
}

use super::canvas_crop_handle::CanvasCropHandle;
use super::canvas_painter::CanvasPainter;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasElement;
use cloud_terrastodon_excalidraw::CanvasImageCrop;
use eframe::egui::Modifiers;
use eframe::egui::Pos2;
use eyre::Result;

/// A press owns one source size until release. Keep the matching action
/// with the preview so a dropped frame cannot leave them out of sync.
pub(super) struct CanvasCropDrag {
    pub origin: Pos2,
    pub handle: CanvasCropHandle,
    pub source: [u32; 2],
    pub preview: Option<(CanvasAction, CanvasImageCrop)>,
}

impl CanvasCropDrag {
    pub fn update(
        &mut self,
        surface: &CanvasPainter,
        item: &CanvasElement,
        pos: Pos2,
        m: Modifiers,
    ) -> Result<()> {
        self.preview = None;
        if pos.distance(self.origin) > 2. {
            let change = self.handle.drag(
                item,
                self.source,
                surface.world(self.origin),
                surface.world(pos),
                m,
            );
            let crop = CanvasImageCrop::resolve(item, self.source, &change)?;
            self.preview = Some((change, crop));
        }
        Ok(())
    }

    pub fn finish(self, item: &CanvasElement, double: bool, m: Modifiers) -> Option<CanvasAction> {
        if let Some((action, _)) = self.preview {
            return Some(action);
        }
        if double {
            return self.handle.restore(item, self.source, m.alt);
        }
        None
    }
}
